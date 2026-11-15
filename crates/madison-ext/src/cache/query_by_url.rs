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
use sea_orm::FromQueryResult as _;
use sea_orm::IntoActiveModel as _;
use sea_orm::ModelTrait as _;
use sea_orm::TransactionTrait;
use sea_orm::prelude::*;
use sea_orm::{ConnectionTrait, DatabaseTransaction, EntityTrait, ExprTrait, JoinType, QueryFilter, QueryOrder, QuerySelect};
use sea_orm::{DbErr, DeleteResult};
use url::Url;

/// Caller must limit to first result.
/// [query_url] is matched fuzzily.
fn repository_query<T>(stmt: T, query_url: &Url) -> T
where
    T: QueryFilter + QueryOrder,
{
    stmt
    .filter(
        Expr::cust(r#"
            "url" || %
        "#).like(
            query_url.join(DISTS_WITH_TRAILING_SLASH).unwrap()
        )
    )
    .order_by_desc(
        orm::repository::Column::Url
    )
}

async fn query_package_index_refs(db: &impl ConnectionTrait, query_url: &Url) -> Result<Vec<ReleaseFileRef>, DbErr> {
    repository_query(orm::repository::Entity::find(), query_url)
    .limit(1)
    .join(JoinType::LeftJoin, orm::repository::Relation::Release.def())
    .join(JoinType::LeftJoin, orm::release::Relation::PackageIndexRef.def())
    .into_partial_model()
    .all(db)
    .await
}

enum TakingDeepRepositoryQueryResult {
    Recent(RepositoryFetchData),

    /// The provided data is stale and needs to be updated.
    /// It has already been removed from the database for the current transaction.
    TakenNeedsUpdate(RepositoryFetchData),

    NoneFound,
}
async fn query_repository_deep_taking(db: &impl ConnectionTrait, query_url: &Url) -> Result<TakingDeepRepositoryQueryResult, DbErr> {
    use TakingDeepRepositoryQueryResult::*;

    let deep_repository = repository_query(orm::repository::Entity::load(), query_url)
        .with((orm::release::Entity, orm::package_index_ref::Entity))
        .one(db)
        .await?;

    Ok(match deep_repository {
        None => NoneFound,
        Some(deep_repository) if deep_repository.is_too_old() => {
            TakenNeedsUpdate(deep_repository.try_into()?)
        },
        Some(deep_repository) => {
            Recent(deep_repository.try_into()?)
        },
    })
}

async fn save_db_update(db: &(impl ConnectionTrait + TransactionTrait), data: RepositoryFetchData) -> Result<(), DbErr> {
    let active_model: orm::repository::ActiveModelEx = data.into();
    let active_model = active_model.update_last_modified_time();
    active_model.save(db).await?;
    Ok(())
}

/// Not fuzzy.
async fn delete_if_db_record(db: &impl ConnectionTrait, url: &Url) -> Result<DeleteResult, DbErr> {
    orm::repository::Entity::delete_by_id(url.as_str()).exec(db).await
}

/// Try fetching, guessing URLs from scratch.
///
/// To be used when [query_url] has no match in the cache.
/// 
/// Returns None if an update was made.
/// Returns empty vector if fetch attempt also found no repository data.
///
/// If fetch attempt fails, deletes the cache entry and returns None.
async fn update_from_scratch(db: &(impl ConnectionTrait + TransactionTrait), query_url: &Url) -> Result<Option<Vec<ReleaseFileRef>>, DbErr> {
    let repository_fetch = http::repository::try_fetch(query_url.to_owned()).await;
    match repository_fetch {
        Some(repository) => {
            save_db_update(db, repository).await?;
            Ok(None)
        }
        None => {
            match delete_if_db_record(db, query_url).await?.rows_affected {
                0 => Ok(Some(Vec::new())),
                _ => Ok(None),
            }
        }
    }
}

/// Returns only the existing values in current cache;
/// does not ignore old values.
pub async fn cached_only(db: &impl ConnectionTrait, query_url: &Url) -> Result<Vec<ReleaseFileRef>, DbErr> {
    query_package_index_refs(db, query_url).await
}

/// Returns existing values in current cache if possible,
/// ignoring cache age.
/// If no records are found for the given URL, attempts to fetch them.
/// 
/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
pub async fn get_or_fetch(db: &DatabaseTransaction, query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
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
pub async fn get_or_update(db: &DatabaseTransaction, query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {

    // Fetch inline.
    let deep_repository_model = repository_query(orm::repository::Entity::load(), query_url)
        .with((orm::release::Entity, orm::package_index_ref::Entity))
        .one(db)
        .await?;

    'exists_route: {
        if let Some(deep_repository_model) = deep_repository_model {

            let cache_time = deep_repository_model.last_modified;
            let is_too_old = deep_repository_model.is_too_old();
            let Ok(deep_repository): Result<RepositoryFetchData, _> = deep_repository_model.clone().try_into() else {
                deep_repository_model.delete(db).await?;
                break 'exists_route;
            };

            // Short-circuit if the record is very recent
            if !is_too_old {
                return Ok(Some(
                    deep_repository
                    .release_files
                    .into_iter()
                    .flat_map(|x| x.package_index_refs)
                    .collect()
                ));
            }

            // Try to update + re-save
            let Ok(updated) = http::repository::cache_refresh(deep_repository, &cache_time).await else {
                deep_repository_model.delete(db).await?;
                break 'exists_route;
            };
            let updated_model: orm::repository::ActiveModelEx = updated.clone().into();
            let _ = updated_model.update(db).await?;

            return Ok(Some(
                updated
                .release_files
                .into_iter()
                .flat_map(|x| x.package_index_refs)
                .collect()
            ));

        }
    }

    // No matching record.
    Ok(update_from_scratch(db, query_url).await?)

}
