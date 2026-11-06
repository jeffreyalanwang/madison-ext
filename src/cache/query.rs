use std::io;
use std::time::SystemTime;
use futures::future::join_all;
use futures::io::copy_buf;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseTransaction, ExprTrait, FromQueryResult, Order, QueryOrder as _, QuerySelect as _, TransactionTrait, raw_sql};
use sea_orm::sea_query::Func;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use url::Url;
use sea_orm::entity::prelude::*;
use crate::args::collection_coords::{CollectionFilter, collection_info};
use crate::cache::{MAX_CACHE_AGE, file_ops::open_or_init_exclusive};
use crate::cache::orm::{get_db_connection, package_index_ref, repo_index};
use crate::cache::path_rules::{all_cached_hashes, hash_to_path};
use crate::consts::DIST_WITH_TRAILING_SLASH;
use crate::http;
use crate::http::etag::CacheUpdate::*;
use crate::http::etag::update_on_etag;
use crate::http::release_file::ReleaseFetchData;
use crate::args::Filter as _;
use crate::util::release_cache_result::ReleaseCacheResult;
use crate::transform_deb_822::process_package_index::process_package_index;
use crate::transform_deb_822::process_release_file::ReleaseFileRef;

/// Return a collection of opened file descriptors
/// of cached package index files that are referenced
/// by the repository matching `query_url` and that
/// match `filters`.
pub async fn get_package_indexes(query_url: Url, filters: CollectionFilter) -> anyhow::Result<Vec<tokio::fs::File>> {
    loop {
        let txn = get_db_connection().await.begin().await?;
    
        let Some(mut package_indexes) = get_or_update_package_index_refs(&txn, &query_url).await? else {
            prune_package_indexes(&txn).await?;

            // Close the transaction + loop to a new one, so
            // that we release our write lock.
            txn.commit().await?;
            continue;
        };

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
        return Ok(out)
    }
}

pub async fn get_urls_starting_with(url_input: String) -> Result<Vec<String>, DbErr> {    
    let db = get_db_connection().await;

    let models = repo_index::Entity::find()
        .filter(
            repo_index::Column::Url.starts_with(url_input)
        )
        .order_by(
            Func::char_length(Expr::col(repo_index::Column::Url)), 
            Order::Asc,
        )
        .all(db)
        .await?;

    let out = models.into_iter().map(|x| x.url).collect();

    Ok(out)
}

/// Returns only the existing values in current cache;
/// does not ignore old values.
async fn get_cached_package_index_refs(db: &impl ConnectionTrait, query_url: &Url) -> Result<Vec<ReleaseFileRef>, DbErr> {//Result<Option<Vec<ReleaseFileRef>>, DbErr> {
    let query_url: String = query_url.join(DIST_WITH_TRAILING_SLASH).unwrap().into();
    ReleaseFileRef::find_by_statement(raw_sql!(Sqlite, r#"
        SELECT "url", "hash" FROM "package_index_ref" 
        WHERE "repo_url" IN (
            SELECT "url" FROM "repo_index"
            WHERE {query_url} LIKE "url" || %
            ORDER BY length("url") DESC LIMIT 1
        )
    "#))
    .all(db)
    .await
}

/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
async fn get_or_update_package_index_refs(db: &(impl ConnectionTrait + TransactionTrait), query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
    
    // Fetch only the data in the main table
    if let Some(record) = {
        let query_url: String = query_url.join(DIST_WITH_TRAILING_SLASH).unwrap().into();
        repo_index::Model::find_by_statement(raw_sql!(Sqlite, r#"
            SELECT * FROM "repo_index"
            WHERE {query_url} LIKE "url" || %
            ORDER BY length("url") DESC LIMIT 1
        "#))
        .one(db)
        .await?
    } {
        // Short-circuit if the record is very recent
        if SystemTime::now() - record.last_modified.into() < MAX_CACHE_AGE {
            return Ok(Some(
                record
                .find_related(package_index_ref::Entity)
                .all(db)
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

                record.save(db).await?;
                return Ok(None);
            }

            // Update last modified/etag/package indexes, return None
            Ok(Update { etag, body }) => {
                match http::release_file::process_fetch(record_url, body).await {
                    ReleaseCacheResult::Ok(package_index_files) => {
                        let package_index_files = package_index_files.iter()
                            .map(|x| x.)

                        let b = repo_index::ActiveModel::builder()
                            .set_url(record.url)
                            .set_last_modified({
                                let t: DateTimeUtc = SystemTime::now().into();
                                t.into()
                            })
                            .set_etag(etag);
                        b.package_indexes.replace_all(package_index_files);
                        b.update(db).await?;
                        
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
        record.delete(db).await?;
        return Ok(None);

    }

    // No matching record. Try fetching, guessing URLs from scratch.
    match http::release_file::try_find_and_fetch(query_url.clone()).await {
        ReleaseCacheResult::Ok(ReleaseFetchData  { url, etag, package_index_files }) => {
            let b = repo_index::ActiveModel::builder()
                .set_url(url)
                .set_last_modified({
                    let t: DateTimeUtc = SystemTime::now().into();
                    t.into()
                })
                .set_etag(etag);
            b.package_indexes.replace_all(package_index_files.into());
            b.save(db).await?;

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
async fn open_package_index_caches(package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> anyhow::Result<Vec<tokio::fs::File>> {
    let futures = package_indexes.into_iter()
        .map(|ReleaseFileRef { hash, url }| async move {
            let path = hash_to_path(&hash);
            open_or_init_exclusive(path, async |file| {
                let fetch = http::package_index_file::fetch(url).await?;
                let processed = process_package_index(fetch);
                copy_buf(processed, &mut file.compat()).await?;
                Ok(())
            })
        });

    let opened_files = join_all(futures).await?;

    Ok(opened_files)
}

/// Delete any package indexes not referenced by the database.
async fn prune_package_indexes(db: &impl ConnectionTrait) -> anyhow::Result<()> {

    let on_local_fs = all_cached_hashes().await?;

    let hashes_in_db: Vec<String> = package_index_ref::Entity::find()
        .select_only()
        .column(package_index_ref::Column::Hash)
        .filter(package_index_ref::Column::Hash.is_in(on_local_fs))
        .distinct()
        .into_tuple()
        .all(db)
        .await?;

    join_all(
        hashes_in_db.iter()
        .map(|hash| hash_to_path(&hash))
        .map(|path| tokio::fs::remove_file(path))
    ).await
        .into_iter()
        .map(|result| result.map_err(Into::into))
        .find(Result::is_err)
        .unwrap_or(Ok(()))
}
