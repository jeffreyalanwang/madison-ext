//! Get package index file refs for a given fuzzy URL.
//!
//! We force a caller to pass a transaction for mutations, so they
//! (which upgrade to a write connection) are not concurrent with
//! file open operations.
//!
//! By returning [None] after any mutations, the caller is
//! forced to commit and restart (and thus downgrade back to read)
//! their transaction.

use crate::cache::orm::{self, GetCacheTime as _, SetCacheTime as _};
use crate::consts::DISTS_WITH_TRAILING_SLASH;
use crate::deb822_transform::release::ReleaseFileRef;
use crate::http;
use crate::http::repository::RepositoryFetchData;
use sea_orm::{QueryTrait, TransactionTrait};
use sea_orm::prelude::*;
use sea_orm::sea_query::{BinOper, Func};
use sea_orm::{
    ConnectionTrait, DatabaseTransaction, EntityTrait, ExprTrait, QueryFilter,
    QueryOrder, QuerySelect
};
use sea_orm::{DbErr, DeleteResult};
use url::Url;

/// [`query_url`] is matched fuzzily.
fn repository_query<T>(stmt: T, query_url: &Url) -> T
where
    T: QueryFilter + QueryOrder,
{
    let query = orm::repository::Entity::find()
        .select_only().column(orm::repository::Column::Url)
        .filter(
            Expr::val(
                query_url.join(DISTS_WITH_TRAILING_SLASH).unwrap().as_str()
            ).binary(
                BinOper::Like,
                orm::repository::Column::Url.into_expr().binary(
                    BinOper::Custom("||"),
                    "%", 
                ),
            )
        )
        .order_by_desc(
            Func::char_length(
                orm::repository::Column::Url.into_expr()
            )
        )
        .limit(1)
        .into_query();
    stmt.filter(
        orm::repository::Column::Url.in_subquery(query)
    )
}

#[cfg(feature = "suggest")]
async fn query_package_index_refs(
    db: &impl ConnectionTrait,
    query_url: &Url,
) -> Result<Vec<ReleaseFileRef>, DbErr> {
    use sea_orm::JoinType;

    repository_query(orm::repository::Entity::find(), query_url)
        .join(
            JoinType::LeftJoin, 
            orm::repository::Relation::Release.def(),
        )
        .join(
            JoinType::LeftJoin,
            orm::release::Relation::PackageIndexRef.def(),
        )
        .into_partial_model()
        .all(db)
        .await
}

async fn insert_deep_repository(
    db: &(impl ConnectionTrait + TransactionTrait),
    data: RepositoryFetchData,
) -> Result<(), DbErr> {
    let active_model: orm::repository::ActiveModelEx = data.into();
    let active_model = active_model.update_last_modified_time();
    active_model.insert(db).await?;
    Ok(())
}

async fn update_deep_repository(
    db: &(impl ConnectionTrait + TransactionTrait),
    data: RepositoryFetchData,
) -> Result<(), DbErr> {
    let active_model: orm::repository::ActiveModelEx = data.into();
    let active_model = active_model.update_last_modified_time();
    active_model.update(db).await?;
    Ok(())
}

/// Not fuzzy.
async fn delete_if_db_record(db: &impl ConnectionTrait, url: &Url) -> Result<DeleteResult, DbErr> {
    orm::repository::Entity::delete_by_id(url.as_str())
        .exec(db)
        .await
}

/// Try fetching, guessing URLs from scratch.
///
/// To be used when [`query_url`] has no match in the cache.
///
/// Returns None if an update was made.
/// Returns empty vector if fetch attempt also found no repository data.
///
/// If fetch attempt fails, deletes the cache entry and returns None.
async fn update_from_scratch(
    db: &(impl ConnectionTrait + TransactionTrait),
    query_url: &Url,
) -> Result<Option<Vec<ReleaseFileRef>>, DbErr> {
    let repository_fetch = http::repository::try_fetch(query_url.to_owned()).await;
    match repository_fetch {
        Some(repository) => {
            insert_deep_repository(db, repository).await?;
            Ok(None)
        }
        None => match delete_if_db_record(db, query_url).await?.rows_affected {
            0 => Ok(Some(Vec::new())),
            _ => Ok(None),
        },
    }
}

/// Returns only the existing values in current cache;
/// does not ignore old values.
#[cfg(feature = "suggest")]
pub async fn cached_only(
    db: &impl ConnectionTrait,
    query_url: &Url,
) -> Result<Vec<ReleaseFileRef>, DbErr> {
    query_package_index_refs(db, query_url).await
}

/// Returns existing values in current cache if possible,
/// ignoring cache age.
/// If no records are found for the given URL, attempts to fetch them.
///
/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
#[cfg(feature = "suggest")]
pub async fn get_or_fetch(
    db: &DatabaseTransaction,
    query_url: &Url,
) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
    if let from_cached = query_package_index_refs(db, query_url).await?
        && !from_cached.is_empty()
    {
        return Ok(Some(from_cached));
    }

    // No matching record.
    Ok(update_from_scratch(db, query_url).await?)
}

/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
pub async fn get_or_update(
    db: &DatabaseTransaction,
    query_url: &Url,
) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
    // Fetch inline.
    let deep_repository_model = repository_query(orm::repository::Entity::load(), query_url)
        .with((orm::release::Entity, orm::package_index_ref::Entity))
        .one(db)
        .await?;

    'exists_route: {
        if let Some(deep_repository_model) = deep_repository_model {
            let cache_time = deep_repository_model.last_modified;
            let is_too_old = deep_repository_model.is_too_old();
            let Ok(deep_repository) = RepositoryFetchData::try_from(deep_repository_model.clone())
                else {
                    deep_repository_model.delete(db).await?;
                    break 'exists_route;
                };

            // Short-circuit if the record is very recent
            if !is_too_old {
                return Ok(Some(
                    deep_repository.release_files
                    .into_iter()
                    .flat_map(|x| x.package_index_refs)
                    .collect()
                ));
            }

            // Try to update + re-save
            let Ok(updated) = http::repository::cache_refresh(deep_repository, &cache_time).await
                else {
                    deep_repository_model.delete(db).await?;
                    break 'exists_route;
                };
            let out = updated.release_files.iter()
                .flat_map(|x| x.package_index_refs.clone())
                .collect();
            update_deep_repository(db, updated).await?;

            return Ok(Some(out));
        }
    }

    // No matching record.
    Ok(update_from_scratch(db, query_url).await?)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use super::*;
    use crate::cache::env::{DbTrait, Env};

    const QUERY_URL: &str = "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/";

    #[cfg(feature = "suggest")]
    #[tokio::test]
    #[test_log::test]
    async fn test_query_package_index_refs_uninitialized() {
        let (env, _guard) = Env::auto_id_test().await;
        let url = Url::parse(QUERY_URL).unwrap();

        let from_cached = query_package_index_refs(&env.db(), &url).await.unwrap();
        assert!(from_cached.is_empty());
    }

    #[cfg(feature = "suggest")]
    #[tokio::test]
    #[test_log::test]
    async fn test_query_package_index_refs_cache_hit() {
        let (env, _guard) = Env::auto_id_test().await;
        let url = Url::parse(QUERY_URL).unwrap();

        // Call once to populate cache
        let result1 = update_from_scratch(&env.db(), &url).await.unwrap();
        assert_matches!(result1, None);
        
        // Ensure second call succeeds with cached value
        let file_refs = query_package_index_refs(&env.db(), &url).await.unwrap();
        assert!(file_refs.len() > 1250);
    }

    #[cfg(feature = "suggest")]
    #[tokio::test]
    #[test_log::test]
    async fn test_get_or_fetch_uninitialized() {
        let (env, _guard) = Env::auto_id_test().await;
        let url = Url::parse(QUERY_URL).unwrap();
        let txn = env.db().begin().await.unwrap();

        let x = get_or_fetch(&txn, &url).await.unwrap();
        txn.commit().await.unwrap();
        assert_matches!(x, None);
    }

    /// Create a fresh environment, 
    /// populate it with a query that updates the database (so returns None),
    /// then query again with [get_or_update].
    #[tokio::test]
    #[test_log::test]
    async fn test_get_or_update_cache_hit() {
        let query_url = QUERY_URL.parse().unwrap();
        let (env, _guard) = Env::auto_id_test().await;
        
        // Call once to populate cache
        let result_1 = update_from_scratch(&env.db(), &query_url).await.unwrap();
        assert_matches!(result_1, None);
        
        // Ensure second call succeeds with cached value
        let txn = env.txn().await.unwrap();
        let result_2 = get_or_update(&txn, &query_url).await.unwrap();
        log::info!("{result_2:#?}");
        assert_matches!(result_2, Some(v) if v.len() > 1250);
    }

    #[tokio::test]
    #[test_log::test]
    async fn test_repository_query_cache_hit() {
        let query_url = QUERY_URL.parse().unwrap();
        let (env, _guard) = Env::auto_id_test().await;

        // Call once to populate cache
        let result_1 = update_from_scratch(&env.db(), &query_url).await.unwrap();
        assert_matches!(result_1, None);

        // Check the cache is considered to be populated
        let result_2 = repository_query(orm::repository::Entity::find(), &query_url)
            .one(&env.txn().await.unwrap())
            .await.unwrap();

        assert!(result_2.is_some());
    }

    #[tokio::test]
    #[test_log::test]
    async fn test_update_from_scratch_populates_database() {
        let query_url = QUERY_URL.parse().unwrap();
        let (env, _guard) = Env::auto_id_test().await;

        // Make sure the repository starts empty
        let result_0 = repository_query(orm::repository::Entity::find(), &query_url)
            .one(&env.db())
            .await.unwrap();
        assert_matches!(result_0, None);

        // Execute
        let result_1 = update_from_scratch(&env.db(), &query_url).await.unwrap();
        assert_matches!(result_1, None);

        // Assert that the database now contains data in each of the 3 tables.
        assert!(orm::repository::Entity::find().one(&env.db()).await.unwrap().is_some());
        assert!(orm::release::Entity::find().one(&env.db()).await.unwrap().is_some());
        assert!(orm::package_index_ref::Entity::find().one(&env.db()).await.unwrap().is_some());

        // Assert that the expected amount of data is contained in each of the 3 tables.
        assert_eq!(orm::repository::Entity::find().count(&env.db()).await.unwrap(), 1);
        assert!(orm::release::Entity::find().count(&env.db()).await.unwrap() > 35);
        assert!(orm::package_index_ref::Entity::find().count(&env.db()).await.unwrap() > 1250);
    }
}