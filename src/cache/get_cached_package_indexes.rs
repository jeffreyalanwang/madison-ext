use std::error::Error;
use std::io;
use std::time::SystemTime;
use futures::future::join_all;
use futures::io::copy_buf;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseTransaction, ExprTrait, Order, QueryOrder as _, QuerySelect as _, TransactionTrait as _};
use sea_orm::sea_query::Func;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use url::Url;
use sea_orm::entity::prelude::*;
use crate::args::{CollectionFilter, collection_info};
use crate::cache::{MAX_CACHE_AGE, file_ops::open_or_init_exclusive};
use crate::cache::orm::{get_db_connection, package_index_ref, repo_index};
use crate::cache::path_rules::{all_cached_hashes, hash_to_path};
use crate::http::etag::CacheUpdate::{NoUpdate, Update};
use crate::http::etag::update_on_etag;
use crate::http::package_index_file::fetch_package_index_file;
use crate::http::release_file::{ReleaseFetchData, process_release_file_fetch, try_find_and_fetch_release_file};
use crate::util::filter::Filter as _;
use crate::util::release_cache_result::ReleaseCacheResult;
use crate::transform_deb_822::process_package_index::process_package_index;
use crate::transform_deb_822::process_release_file::ReleaseFileRef;

/// Return a collection of opened file descriptors
/// of cached package index files that are referenced
/// by the repository matching `query_url` and that
/// match `filters`.
pub async fn get_cached_package_indexes(query_url: Url, filters: CollectionFilter) -> Result<Option<Vec<tokio::fs::File>>, Box<dyn Error>> {
    loop {
        let txn = get_db_connection().await.begin().await?;
    
        let Some(mut package_indexes) = get_package_indexes_or_update(&txn, &query_url).await? else {
            prune_package_indexes(&txn).await?;

            // Close the transaction + loop to a new one, so
            // that we release our write lock.
            txn.commit().await?;
            continue;
        };

        if package_indexes.is_empty() {
            return Ok(None);
        }

        package_indexes.retain(|package_index| 
            filters.matches(package_index)
        );
        package_indexes.sort_by_key(|package_index|
            collection_info(package_index)
                .map(|x| x.architecture)
                .filter(|&arch| arch != "source")
                .unwrap_or_default()
                .to_string()
        );
    
        // With the read-lock database transaction active, 
        // fetch non-available cache files, open all of them,
        // and return.
        let out = open_package_index_caches(package_indexes).await?; 
        drop(txn);
        return Ok(Some(out))
    }
}

/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
async fn get_package_indexes_or_update(txn: &DatabaseTransaction, query_url: &Url) -> Result<Option<Vec<ReleaseFileRef>>, Box<dyn Error>> {
    
    // Fetch only the data in the main table
    if let Some(record) = repo_index::Entity::find()
        .filter(
            Expr::cust_with_exprs("CONCAT({}, '%')", vec![Expr::col(repo_index::Column::Url)])
                .like(query_url.join("dist/").unwrap())
        )
        .order_by(
            Func::char_length(Expr::col(repo_index::Column::Url)), 
            Order::Desc
        )
        .one(txn)
        .await?
    {
        // Short-circuit if the record is very recent
        if SystemTime::now() - record.last_modified.into() < MAX_CACHE_AGE {
            return Ok(Some(
                record
                .find_related(package_index_ref::Entity)
                .all(txn)
                .await?
                .iter().map(|package_index_ref::Model { hash, url, .. }|
                    Ok(ReleaseFileRef { 
                        hash: hash.to_string(), 
                        url: url.parse()?,
                    })
                ).collect()?
            ));
        }

        // Fetch + check etag, begin streaming new data
        let record_url = record.url.parse()?;
        match update_on_etag(
            record_url,
            record.etag.as_deref(),
        ).await {

            // Update last modified time, return None
            Ok(NoUpdate) => {
                let mut record: repo_index::ActiveModel = record.into();
                record.last_modified = Set({
                    let t: DateTimeUtc = SystemTime::now().into();
                    t.into()
                });

                record.save(txn).await?;
                return Ok(None);
            }

            // Update last modified/etag/package indexes, return None
            Ok(Update { etag, body }) => {
                match process_release_file_fetch(record_url, body).await {
                    ReleaseCacheResult::Ok(package_index_files) => {
                        let b = repo_index::ActiveModel::builder()
                            .set_url(record.url)
                            .set_last_modified({
                                let t: DateTimeUtc = SystemTime::now().into();
                                t.into()
                            })
                            .set_etag(etag);
                        b.package_indexes.replace_all(package_index_files);
                        b.update(txn).await?;
                        
                        // record.save(txn).await?;
                        return Ok(None);
                    }
                    ReleaseCacheResult::NotARepository => {},
                    ReleaseCacheResult::Err(_) => {},
                }
            }

            Err(_) => {}

        };

        // Fall-through cases: delete + continue
        record.delete(txn).await?;
        return Ok(None);

    }

    // No matching record. Try fetching, guessing URLs from scratch.
    match try_find_and_fetch_release_file(query_url.clone()).await {
        ReleaseCacheResult::Ok(ReleaseFetchData  { url, etag, package_index_files }) => {
            let b = repo_index::ActiveModel::builder()
                .set_url(url)
                .set_last_modified({
                    let t: DateTimeUtc = SystemTime::now().into();
                    t.into()
                })
                .set_etag(etag);
            b.package_indexes.replace_all(package_index_files.into());
            b.save(txn).await?;

            Ok(None)
        },
        ReleaseCacheResult::NotARepository => {
            Ok(Some(Vec::new()))
        },
        ReleaseCacheResult::Err(error) => {
            Err(error.into())
        },
    }

}

/// return opened FDs (allowing concurrent delete on Unix-like systems)
async fn open_package_index_caches(package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> Result<Vec<tokio::fs::File>, DbErr> {
    let futures = package_indexes.into_iter()
        .map(|ReleaseFileRef { hash, url }| async move {
            let path = hash_to_path(&hash);
            open_or_init_exclusive(path, async |file| {
                let fetch = fetch_package_index_file(url).await?;
                let processed = process_package_index(fetch);
                copy_buf(processed, &mut file.compat()).await?;
                Ok(())
            })
        });

    let opened_files = join_all(futures).await?;

    Ok(opened_files)
}

/// Delete any package indexes not referenced by the database.
async fn prune_package_indexes(txn: &DatabaseTransaction) -> io::Result<()> {

    let on_local_fs = all_cached_hashes().await?;

    #[derive(DerivePartialModel)]
    #[sea_orm(entity = "package_index_ref::Entity")]
    struct HashOnly { hash: String }

    let in_db: Vec<HashOnly> = package_index_ref::Entity::find()
        .filter(package_index_ref::Column::Hash.is_in(on_local_fs))
        .distinct()
        .into_partial_model()
        .all(txn)
        .await
        .map_err(|e| io::Error::other(e))?;

    let futures = in_db.iter()
        .map(|record| hash_to_path(&record.hash))
        .map(|path| tokio::fs::remove_file(path));
    let results = join_all(futures).await;

    for result in results {
        if let Err(error) = result {
            return Err(error);
        }
    }
    return Ok(());
}
