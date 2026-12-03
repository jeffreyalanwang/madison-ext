use crate::{
    cache::package_index_lock::OpenedPackageIndex,
    cache::package_index_lock::open_or_fetch_package_index_caches,
    cache::prune::prune_package_indexes,
    deb822_transform::release::ReleaseFileRef
};
use sea_orm::sea_query::value::prelude::chrono::TimeDelta;
use url::Url;

mod query_by_url;
mod prune;
pub mod env;
pub mod orm;
pub mod package_index_lock;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: TimeDelta = TimeDelta::minutes(30);

/// Query functions that use cache records even if they are too old,
/// and optionally make no network requests at all.
/// 
/// For use with completions.
#[cfg(feature = "suggest")]
pub mod no_update {
    use crate::cache::package_index_lock::{OpenedPackageIndex, open_available_package_index_caches, open_or_fetch_package_index_caches};
    use crate::cache::prune::prune_package_indexes;
    use crate::cache::{env, query_by_url};
    use crate::deb822_transform::release::ReleaseFileRef;
    use sea_orm::sea_query::{Expr, Func};
    use sea_orm::{ColumnTrait as _, DbErr, EntityTrait as _, Order, QueryFilter as _, QueryOrder as _, TransactionTrait};
    use url::Url;
    use crate::cache::orm::repository;

    /// Query URLs known in cache to point to repositories
    /// (even if their records are outdated).
    /// 
    /// For suggesting repo URL completions.
    pub async fn get_urls_starting_with(
        env: &impl env::DbTrait,
        url_input: String,
    ) -> Result<Vec<String>, DbErr> {
        let db = env.db();

        let models = repository::Entity::find()
            .filter(
                repository::Column::Url.starts_with(url_input)
            )
            .order_by(
                Func::char_length(Expr::col(repository::Column::Url)), 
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
        query_url: Url,
    ) -> anyhow::Result<Vec<ReleaseFileRef>> {
        Ok({
            let db = env.db();
            if !WITH_FETCH {
                query_by_url::cached_only(&db, &query_url).await?
            } else {
                let txn = db.begin().await?;
                let out = match query_by_url::get_or_fetch(&txn, &query_url).await? {
                    Some(vec) => vec,
                    None => query_by_url::cached_only(&txn, &query_url).await?,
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
        filter_collection: impl Fn(&ReleaseFileRef) -> bool,
    ) -> anyhow::Result<Vec<OpenedPackageIndex>> {
        loop {
            let txn = env.txn().await?;
            
            let mut package_indexes = if WITH_FETCH {
                match query_by_url::get_or_fetch(&txn, &query_url).await? {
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
                query_by_url::cached_only(&txn, &query_url).await?
            };
            
            log::info!("Got {} package index files", package_indexes.len());
            package_indexes.retain(filter_collection);
            log::info!("Filtered down to {} package index files", package_indexes.len());
            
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

    #[cfg(test)]
    mod test {
        use std::{assert_matches, sync::Arc};
        use sea_orm::{ColumnTrait as _, ConnectionTrait as _, DbErr, EntityTrait as _, ExprTrait as _, FromQueryResult, IdenStatic as _, JoinType, PartialModelTrait as _, QueryFilter as _, QueryOrder as _, QueryResult, QuerySelect as _, RelationTrait as _, SelectModel, SelectorTrait as _, TransactionTrait as _, sea_query::{BinOper, Expr, Func}};
        use url::Url;
        use crate::{Env, cache::{env::DbTrait as _, orm, query_by_url}, consts::DISTS_WITH_TRAILING_SLASH, deb822_transform::release::ReleaseFileRef};

        #[tokio::test]
        #[test_log::test]
        async fn test_get_package_index_refs_with_fetch() {
            let (env, _guard) = Env::auto_id_test().await;
            let url = Url::parse("https://deb.debian.org/debian/dists/trixie/main/binary-amd64/").unwrap();
            let file_refs = super::get_package_index_refs::<true>(&env, url).await.unwrap();
            assert!(file_refs.len() > 1250);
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
    filter_collection: impl Fn(&ReleaseFileRef) -> bool,
) -> anyhow::Result<Vec<OpenedPackageIndex>> {
    loop {
        let txn = env.txn().await?;
    
        let Some(mut package_indexes) = query_by_url::get_or_update(&txn, &query_url).await? else {
            prune_package_indexes(env, &txn).await?;

            // Close the transaction + loop to a new one, so
            // that we release our write lock.
            txn.commit().await?;
            continue;
        };

        log::info!("Got {} package index files", package_indexes.len());
        package_indexes.retain(filter_collection);
        log::info!("Filtered down to {} package index files", package_indexes.len());
    
        // With the read-lock database transaction active, 
        // fetch non-available cache files, open all of them,
        // and return.
        let out = open_or_fetch_package_index_caches(env, package_indexes).await?;
        drop(txn); // note: we should have made no writes at this point
        return Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use crate::cache::env::Env;
    use super::*;

    const QUERY_URL: &str = "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/";
    const EMPTY_XZ_CHECKSUM: &str = "0040f94d11d0039505328a90b2ff48968db873e9e7967307631bf40ef5679275";

    /// Note: this test fetches all ~1600 package index files from
    /// Debian's APT servers. So, it is run multithreaded to reduce
    /// run time. Also note that on WSL under mirrored networking mode,
    /// the ephemeral ports allocated to Linux may be exhausted; this can
    /// be fixed by switching to NAT in WSL settings.
    #[tokio::test(flavor = "multi_thread")]
    #[test_log::test]
    async fn test_get_updated_package_indexes() {        
        let (env, _guard) = Env::auto_id_test().await;
        
        let results = get_updated_package_indexes(
            &env, 
            QUERY_URL.parse().unwrap(), 
            |_| true,
        ).await.unwrap();

        assert!(results.len() > 1000, "Only got {} results", results.len())
    }

    #[tokio::test(flavor = "multi_thread")]
    #[test_log::test]
    async fn test_get_updated_package_indexes_filtered_non_empty() {
        let (env, _guard) = Env::auto_id_test().await;
        
        let result = get_updated_package_indexes(
            &env, 
            QUERY_URL.parse().unwrap(), 
            |x| x.hash != EMPTY_XZ_CHECKSUM,
        ).await;

        let items = result.unwrap();
        assert!(!items.is_empty(), "Did not find results matching filter");
    }

    #[tokio::test]
    #[test_log::test]
    async fn test_get_updated_package_indexes_filtered_only_empty() {
        let (env, _guard) = Env::auto_id_test().await;
        
        let result = get_updated_package_indexes(
            &env, 
            QUERY_URL.parse().unwrap(), 
            |x| x.hash == EMPTY_XZ_CHECKSUM,
        ).await;
        
        let items = result.unwrap();
        assert!(!items.is_empty(), "EMPTY_XZ_CHECKSUM did not match any items");
    }

    #[tokio::test]
    async fn test_get_updated_package_indexes_no_filter_matches() {
        let (env, _guard) = Env::auto_id_test().await;
        
        let result = get_updated_package_indexes(
            &env, 
            QUERY_URL.parse().unwrap(), 
            |_| false,
        ).await;

        let items = result.unwrap();
        assert!(items.is_empty(), "filter unexpectedly matched items");
    }

}