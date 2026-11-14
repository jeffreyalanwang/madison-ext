//! Fuzzily determine a repository's root URL,
//! and parse all available release files at the same time
//! (required as part of an implementation detail).

use crate::consts::DISTS;
use crate::http;
use crate::http::release_file::ReleaseFetchData;
use crate::http::{HTTP_CLIENT, walk_remote};
use anyhow::anyhow;
use chrono::Utc;
use futures::stream::{FuturesOrdered, FuturesUnordered};
use macros::select_first_some;
use std::borrow::Cow;
use stream_find::StreamFind;
use tokio_stream::StreamExt;
use url::Url;

pub struct Repository {
    /// For a structured repository, ends in `/dists/`.
    pub repository_dir: Url,
    /// For a structured repository, one item per suite.
    pub release_files: Vec<ReleaseFetchData>
}

mod structured_repository {
    use super::Repository;
    use crate::consts::DISTS;
    use crate::http::{STREAM_MAX_CONCURRENT, release_file, walk_remote};
    use chrono::Utc;
    use futures::{StreamExt as _, stream};
    use tokio_stream::StreamExt as _;
    use url::Url;

    /// Create a structured repository URL.
    /// Returned value ends in `/dists/` with trailing slash.
    fn ensure_ends_dist(mut query_url: Url) -> Url {
        if query_url.path_segments().unwrap().any(|sgmt| sgmt == DISTS) {
            // Pop everything after `/dists`
            while let Some(last_segment) = query_url.path_segments().unwrap().next_back()
                && last_segment != DISTS
            {
                query_url.path_segments_mut().unwrap().pop();
            }
        } else {
            // Add a `/dists`
            query_url.path_segments_mut().unwrap().push(DISTS);
        }

        query_url.path_segments_mut().unwrap().push("");

        query_url
    }

    async fn child_dirs(query_url: Url) -> Option<impl IntoIterator<Item = Url>> {
        Some(walk_remote::list_children(query_url.clone())
            .await.ok()?
            .into_iter()
            .filter(|child| child.path().ends_with("/")))
    }

    pub async fn try_fetch(query_url: Url) -> Option<Repository> {
        let repository_dir = ensure_ends_dist(query_url);

        let child_dirs = child_dirs(repository_dir.clone()).await?;
        let suites = stream::iter(child_dirs)
            .filter_map(async |suite_dir| release_file::try_fetch_for(suite_dir).await.ok())
            .buffered(STREAM_MAX_CONCURRENT).collect().await;

        if suites.is_empty() {
            return None;
        }

        Some(Repository {
            repository_dir,
            release_files: suites,
        })
    }

    pub async fn cache_refresh(
        Repository { repository_dir, release_files }: &Repository,
        cache_time: &chrono::DateTime<Utc>
    ) -> Option<Repository> {
        use crate::http::release_file::CacheRefresh::*;

        let child_dirs = child_dirs(repository_dir.clone()).await?;
        let suites = stream::iter(child_dirs)
            // By mapping the newly-fetched [child_dirs],
            // we filter out cached values that are no longer present,
            // and add new values not present in [cached].
            .filter_map(async |suite_dir| {
                let matching_release_data = release_files.iter().find(|release_file| {
                    let release_file_url = release_file.url.as_str();
                    let suite_dir = suite_dir.as_str();
                    release_file_url.starts_with(suite_dir)
                });
                match matching_release_data {
                    Some(release_file) => {
                        release_file::cache_refresh(release_file.url.clone(), cache_time)
                        .await
                        .unwrap_or_else(|| release_file.clone())
                    }
                    None => {
                        release_file::try_fetch_for(suite_dir)
                        .await
                    }
                }
            })
            .buffered(STREAM_MAX_CONCURRENT).collect().await;

        if suites.is_empty() {
            return None;
        }

        Some(Repository {
            repository_dir,
            release_files: suites,
        })
    }
}

mod flat_repository {
    use super::Repository;
    use crate::http::release_file;
    use chrono::Utc;
    use std::borrow::Cow;
    use url::Url;

    pub async fn try_fetch(query_url: Url) -> Option<Repository> {
        let release_file = release_file::try_fetch_for(query_url.clone()).await.ok()?;
        Some(Repository {
            repository_dir: query_url,
            release_files: vec![release_file],
        })
    }

    pub async fn cache_refresh(
        cached: &Repository,
        cache_time: &chrono::DateTime<Utc>
    ) -> Option<Cow<Repository>> {
        use crate::http::release_file::CacheRefresh::*;
        let release_file = cached.release_files.first().filter(cached.release_files.len() == 1)?;

        let cache_update = release_file::cache_refresh(release_file.url.clone(), cache_time).await.ok()?;
        Some(
            match cache_update {
                NoUpdate => Cow::Borrowed(cached),
                Update(updated_release_file) => Cow::Owned(
                    Repository {
                        repository_dir: cached.repository_dir.clone(),
                        release_files: vec![updated_release_file],
                    }
                ),
            }
        )
    }
}

pub async fn try_fetch(query_url: Url) -> Option<Repository> {
    // Prefer checking as a structured repository, because otherwise,
    // [flat_repository] would also accept a URL pointing directly to a suite.
    select_first_some![
        structured_repository::try_fetch(query_url.clone()),
        flat_repository::try_fetch(query_url.clone()),
    ]
}

/// To support idempotency in cache operations, this function
/// returns an owned [Repository] even when no update is required.
pub async fn cache_refresh(cached: Repository, cache_time: &chrono::DateTime<Utc>) -> anyhow::Result<Repository> {
    select_first_some![
        structured_repository::cache_refresh(&cached, cache_time).then(Cow::Owned),
        flat_repository::cache_refresh(&cached, cache_time),
    ]
    .map(|result| match result {
        Cow::Owned(refreshed) => refreshed,
        Cow::Borrowed(_) => cached,
    })
    .ok_or_else(||
        anyhow!("No repository found")
    )
}
