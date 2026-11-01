use std::error::Error;
use std::io;
use std::time::SystemTime;
use futures::future::join_all;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseTransaction, Order};
use sea_orm::sea_query::Func;
use url::Url;
use sea_orm::entity::prelude::*;
use crate::cache::{MAX_CACHE_AGE, open_or_init_exclusive};
use crate::cache::orm::{get_db_connection, package_index_ref, repo_index};
use crate::cache::path_rules::{all_cached_hashes, hash_to_path};
use crate::http::etag::CacheUpdate::{NoUpdate, Update};
use crate::http::etag::update_on_etag;
use crate::http::package_index_file::fetch_package_index_file;
use crate::http::release_file::{ReleaseFetchData, process_release_file_fetch, try_find_and_fetch_release_file};
use crate::util::bytes_try_stream_ext::BytesTryStreamExt as _;
use crate::util::collection_coords::CollectionFilter;
use crate::util::release_cache_result::ReleaseCacheResult;
use crate::util::try_stream_handler::TryStreamExt as _;
use crate::transform_deb_822::process_package_index::process_package_index_lines;
use crate::transform_deb_822::process_release_file::ReleaseFileRef;

/// Return a collection of opened file descriptors
/// of cached package index files that are referenced
/// by the repository matching `query_url` and that
/// match `filters`.
pub async fn get_cached_package_indexes(query_url: Url, filters: impl CollectionFilter) -> ReleaseCacheResult<Vec<tokio::fs::File>> {
    loop {
        let txn = get_db_connection().await
            .begin().await?;
    
        let Some(package_indexes) = get_package_indexes_or_update(txn, query_url).await? else {
            prune_package_indexes(txn).await?;

            // Close the transaction + loop to a new one, so
            // that we release our write lock.
            txn.commit().await?;
            continue;
        };

        if package_indexes.is_empty() {
            return ReleaseCacheResult::NotARepository
        }

        let filtered = package_indexes.filter(|package_index| 
            filters.matches(package_index)
        );
    
        // With the read-lock database transaction active, 
        // fetch non-available cache files, open all of them,
        // and return.
        let out = open_package_index_caches(filtered).await?; 
        txn.close();
        return ReleaseCacheResult::Ok(out)
    }
}

/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
async fn get_package_indexes_or_update(txn: &DatabaseTransaction, query_url: Url) -> Result<Option<Vec<ReleaseFileRef>>, Box<dyn Error>> {
    
    // Fetch only the data in the main table
    if let Some(record) = repo_index::Entity::find()
        .filter(
            Expr::val(query_url.join("dist/"))
                .starts_with(repo_index::Column::Url)
        )
        .order_by(
            Func::char_length(Expr::col(repo_index::Column::Url)), 
            Order::Desc
        )
        .first(txn)
        .await?
    {
        // Short-circuit if the record is very recent
        if SystemTime::now() - record.last_modified < MAX_CACHE_AGE {
            return Ok(Some(
                record
                .find_related(package_index_ref::Entity)
                .all(txn)
                .await?
            ));
        }

        // Fetch + check etag, begin streaming new data
        match update_on_etag(
            record.url,
            record.etag.as_deref(),
        ).await {

            // Update last modified time, return None
            Ok(NoUpdate) => {
                let mut record: repo_index::ActiveModel = record.into();
                record.last_modified = Set(SystemTime::now().into());

                record.save(txn).await?;
                return Ok(None);
            }

            // Update last modified/etag/package indexes, return None
            Ok(Update { etag, body }) => {
                match process_release_file_fetch(record.url, body).await {
                    ReleaseCacheResult::Ok(package_index_files) => {
                        let mut record: repo_index::ActiveModel = record.into();
                        record.last_modified = Set(SystemTime::now().into());
                        record.etag = Set(etag);
                        record.package_indexes.replace_all(package_index_files);
                        
                        record.save(txn).await?;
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
    match try_find_and_fetch_release_file(query_url).await {
        ReleaseCacheResult::Ok(ReleaseFetchData  { url, etag, package_index_files }) => {
            repo_index::ActiveModel::builder()
                .set_url(url)
                .set_last_modified(SystemTime::now())
                .set_etag(etag)
                .set_package_indexes(package_index_files)
                .save(txn)
                .await?;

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
                let lines_stream = fetch_package_index_file(url).await.lines();
                let processed_lines = lines_stream.try_consume(process_package_index_lines);
                while let Some(line) = processed_lines.next().await {
                    writeln!(file, "{}", line)?;
                }
            })
        });

    let opened_files = join_all(futures).await?;

    Ok(opened_files)
}

/// Delete any package indexes not referenced by the database.
async fn prune_package_indexes(txn: &DatabaseTransaction) -> io::Result<()> {

    let on_local_fs = all_cached_hashes().await;

    #[derive(DerivePartialModel)]
    #[sea_orm(entity = "package_index_ref::Entity")]
    struct HashOnly { hash: String }

    let in_db: Vec<HashOnly> = package_index_ref::Entity::find()
        .filter(package_index_ref::Column::Hash.is_in(on_local_fs))
        .into_partial_model()
        .distinct()
        .all(txn)
        .await?;

    let futures = in_db.iter()
        .map(|record| hash_to_path(&record.hash))
        .map(|path| tokio::fs::remove_file(path));
    join_all(futures).await.map(|| ())
}
