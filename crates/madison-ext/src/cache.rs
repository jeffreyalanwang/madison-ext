use crate::{
    cache::open_package_index_caches::OpenedPackageIndex,
    cache::open_package_index_caches::open_or_fetch_package_index_caches,
    cache::prune::prune_package_indexes,
    transform_deb_822::process_release_file::ReleaseFileRef
};
use sea_orm::sea_query::value::prelude::chrono::TimeDelta;
use url::Url;

mod get_package_index_refs;
mod prune;
pub mod env;
pub mod orm;
pub mod open_package_index_caches;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: TimeDelta = TimeDelta::minutes(1);

/// Query functions that use cache records even if they are too old,
/// and optionally make no network requests at all.
/// 
/// For use with completions.
pub mod no_update {
    use crate::cache::open_package_index_caches::{OpenedPackageIndex, open_available_package_index_caches, open_or_fetch_package_index_caches};
    use crate::cache::orm::repo_index;
    use crate::cache::prune::prune_package_indexes;
    use crate::cache::{env, get_package_index_refs};
    use crate::transform_deb_822::process_release_file::ReleaseFileRef;
    use sea_orm::sea_query::{Expr, Func};
    use sea_orm::{ColumnTrait as _, DbErr, EntityTrait as _, Order, QueryFilter as _, QueryOrder as _, TransactionTrait};
    use url::Url;

    /// Query URLs known in cache to point to repositories
    /// (even if their records are outdated).
    /// 
    /// For suggesting repo URL completions.
    pub async fn get_urls_starting_with(
        env: &impl env::DbTrait,
        url_input: String
    ) -> Result<Vec<String>, DbErr> {
        let db = env.db();

        let models = repo_index::Entity::find()
            .filter(
                repo_index::Column::Url.starts_with(url_input)
            )
            .order_by(
                Func::char_length(Expr::col(repo_index::Column::Url)), 
                Order::Asc,
            )
            .all(&db)
            .await?;

        let out = models.into_iter().map(|x| x.url).collect();

        Ok(out)
    }

    /// Query package index file refs, given a URL.
    /// 
    /// For suggesting completions for any of the collection filters.
    pub async fn get_package_index_refs<const WITH_FETCH: bool>(
        env: &impl env::DbTrait,
        query_url: Url
    ) -> anyhow::Result<Vec<ReleaseFileRef>> {
        Ok({
            let db = env.db();
            if !WITH_FETCH {
                get_package_index_refs::cached_only(&db, &query_url).await?
            } else {
                let txn = db.begin().await?;
                let out = match get_package_index_refs::get_or_fetch(&txn, &query_url).await? {
                    Some(vec) => vec,
                    None => get_package_index_refs::cached_only(&txn, &query_url).await?,
                };
                txn.commit().await?;
                out
            }
        })
    }

    /// For suggesting package completions.
    pub async fn get_package_indexes<const WITH_FETCH: bool>(
        env: &(impl env::DbTrait + env::PackageIndexListTrait),
        query_url: Url,
        filter_collection: impl Fn(&ReleaseFileRef) -> bool
    ) -> anyhow::Result<Vec<OpenedPackageIndex>> {
        loop {
            let txn = env.txn().await?;
            
            let mut package_indexes = if WITH_FETCH {
                match get_package_index_refs::get_or_fetch(&txn, &query_url).await? {
                    Some(package_indexes) => package_indexes,
                    _ => {
                        prune_package_indexes(env, &txn).await?;

                        // Close the transaction + loop to a new one, so
                        // that we release our write lock.
                        txn.commit().await?;
                        continue;
                    }
                }
            } else {
                get_package_index_refs::cached_only(&txn, &query_url).await?
            };
            
            package_indexes.retain(filter_collection);
            
            // With the read-lock database transaction active, 
            // open all of them and return.
            let out = if WITH_FETCH {
                open_or_fetch_package_index_caches(env, package_indexes).await?
            } else {
                open_available_package_index_caches(env, package_indexes).await?
            }; 
            drop(txn);
            return Ok(out)
        }
    }
}

/// Return a collection of opened file descriptors
/// of cached package index files that are referenced
/// by the repository matching `query_url` and that
/// match `filters`.
pub async fn get_updated_package_indexes(
    env: &(impl env::DbTrait + env::PackageIndexListTrait),
    query_url: Url,
    filter_collection: impl Fn(&ReleaseFileRef) -> bool
) -> anyhow::Result<Vec<OpenedPackageIndex>> {
    loop {
        let txn = env.txn().await?;
    
        let Some(mut package_indexes) = get_package_index_refs::get_or_update(&txn, &query_url).await? else {
            prune_package_indexes(env, &txn).await?;

            // Close the transaction + loop to a new one, so
            // that we release our write lock.
            txn.commit().await?;
            continue;
        };

        package_indexes.retain(filter_collection);
    
        // With the read-lock database transaction active, 
        // fetch non-available cache files, open all of them,
        // and return.
        let out = open_or_fetch_package_index_caches(env, package_indexes).await?;
        drop(txn);
        return Ok(out)
    }
}
