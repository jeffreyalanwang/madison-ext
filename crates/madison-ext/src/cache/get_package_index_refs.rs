use crate::cache::orm::package_index_ref;
use crate::cache::orm::repo_index;
use crate::consts::DIST_WITH_TRAILING_SLASH;
use crate::http;
use crate::http::etag::CacheUpdate::*;
use crate::http::etag::update_on_etag;
use crate::http::release_file::{ReleaseCacheResult, ReleaseFetchData};
use crate::transform_deb_822::process_release_file::ReleaseFileRef;
use sea_orm::ConnectionTrait;
use sea_orm::DbErr;
use sea_orm::FromQueryResult as _;
use sea_orm::IntoActiveModel as _;
use sea_orm::ModelTrait as _;
use sea_orm::TransactionTrait;
use sea_orm::raw_sql;
use url::Url;
use crate::cache::get_package_index_refs;

async fn query_best_repo_index_for_repo_url(db: &impl ConnectionTrait, query_url: &Url) -> anyhow::Result<Option<repo_index::Model>> {
    let query_url: String = query_url.join(DIST_WITH_TRAILING_SLASH)?.into();
    repo_index::Model::find_by_statement(raw_sql!(Sqlite, r#"
                SELECT * FROM "repo_index"
                WHERE {query_url} LIKE "url" || %
                ORDER BY length("url") DESC LIMIT 1
            "#))
    .one(db)
    .await
        .map_err(Into::into)
}

async fn query_best_package_index_refs_for_repo_url(db: &impl ConnectionTrait, query_url: &Url) -> Result<Vec<ReleaseFileRef>, DbErr> {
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

fn construct_db_update(url: impl Into<String>, etag: Option<String>, package_index_files: Vec<ReleaseFileRef>) -> repo_index::ActiveModelEx {
    let mut b = repo_index::ActiveModel::builder()
        .set_url(url)
        .update_last_modified_time()
        .set_etag(etag);
    b.package_indexes.replace_all({
        package_index_files.into_iter()
        .map(|x| x.into_active_model())
        .map(Into::into)
    });
    b
}

/// Try fetching, guessing URLs from scratch.
/// 
/// Returns None if an update was made.
/// Returns empty vector if fetch attempt also found no repository data.
async fn update_from_scratch(db: &(impl ConnectionTrait + TransactionTrait), query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
    match http::release_file::try_find_and_fetch(query_url.clone()).await {
        ReleaseCacheResult::Ok(ReleaseFetchData  { url, etag, package_index_files }) => {
            construct_db_update(url, etag, package_index_files).save(db).await?;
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

/// Returns only the existing values in current cache;
/// does not ignore old values.
pub async fn cached_only(db: &impl ConnectionTrait, query_url: &Url) -> Result<Vec<ReleaseFileRef>, DbErr> {
    query_best_package_index_refs_for_repo_url(db, query_url).await
}

/// Returns existing values in current cache if possible,
/// ignoring cache age.
/// If no records are found for the given URL, attempts to fetch them.
/// 
/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
pub async fn get_or_fetch(db: &(impl ConnectionTrait + TransactionTrait), query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {
    if let from_cached = query_best_package_index_refs_for_repo_url(db, query_url).await? 
        && !from_cached.is_empty() 
    {
        return Ok(Some(from_cached));
    }

    // No matching record.
    update_from_scratch(db, query_url).await
}

/// Returns None if modifications were made.
/// Returns empty vector if not a repository.
pub async fn get_or_update(db: &(impl ConnectionTrait + TransactionTrait), query_url: &Url) -> anyhow::Result<Option<Vec<ReleaseFileRef>>> {

    // Fetch only the data in the main table
    if let Some(record) = query_best_repo_index_for_repo_url(db, query_url).await? {
        // Short-circuit if the record is very recent
        if !record.is_too_old() {
            return Ok(Some(
                record
                .find_related(package_index_ref::Entity)
                .into_partial_model()
                .all(db)
                .await?
            ));
        }

        // Fetch + check etag, begin streaming new data
        let record_url: Url = record.url.parse()?;
        match update_on_etag(
            record_url.clone(),
            record.etag.as_deref(),
        ).await {

            // Update last modified time, return None
            Ok(NoUpdate) => {
                record.into_active_model().into_ex()
                    .update_last_modified_time()
                    .save(db).await?;
                return Ok(None);
            }

            // Update last modified/etag/package indexes, return None
            Ok(Update { etag, body }) => {
                match http::release_file::process_fetch(record_url, body).await {
                    ReleaseCacheResult::Ok(package_index_files) => {
                        construct_db_update(record.url, etag, package_index_files).update(db).await?;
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

    // No matching record.
    update_from_scratch(db, query_url).await

}
