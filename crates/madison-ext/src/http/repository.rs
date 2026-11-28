//! Fuzzily determine a repository's root URL,
//! and parse all available release files at the same time
//! (required as part of an implementation detail).

use crate::http::release_file::ReleaseFetchData;
use anyhow::anyhow;
use chrono::Utc;
use macros::filter_select_first;
use std::borrow::Cow;
use std::pin::Pin;
use tokio_stream::StreamExt;
use url::Url;

#[derive(Debug, Clone)]
pub struct RepositoryFetchData {
    /// For a structured repository, ends in `/dists/`.
    pub repository_dir: Url,
    /// For a structured repository, one item per suite.
    pub release_files: Vec<ReleaseFetchData>
}

mod structured_repository {
    use std::future;
    use super::RepositoryFetchData;
    use crate::consts::DISTS;
    use crate::http::{STREAM_MAX_CONCURRENT, release_file, walk_remote};
    use chrono::Utc;
    use futures::{StreamExt as _, stream};
    use url::Url;
    use crate::http::release_file::ReleaseFetchData;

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

    async fn child_dirs(query_url: Url) -> Option<impl IntoIterator<IntoIter = impl Iterator<Item = Url> + Send>> {
        Some(walk_remote::list_children(query_url.clone())
            .await.ok()?
            .into_iter()
            .filter(|child| child.path().ends_with('/')))
    }

    pub async fn try_fetch(query_url: Url) -> Option<RepositoryFetchData> {
        let repository_dir = ensure_ends_dist(query_url);

        let child_dirs = child_dirs(repository_dir.clone()).await?;
        let suites: Vec<ReleaseFetchData> = stream::iter(child_dirs)
            .map(release_file::try_fetch_for)
            .buffered(STREAM_MAX_CONCURRENT)
            .filter_map(async |result| result.ok())
            .collect().await;

        if suites.is_empty() {
            return None;
        }

        Some(RepositoryFetchData {
            repository_dir,
            release_files: suites,
        })
    }

    pub async fn cache_refresh(
        RepositoryFetchData { repository_dir, release_files }: &RepositoryFetchData,
        cache_time: &chrono::DateTime<Utc>
    ) -> Option<RepositoryFetchData> {
        use crate::http::release_file::CacheRefresh::{NoUpdate, Update};

        let child_dirs = child_dirs(repository_dir.clone()).await?;
        let suites: Vec<ReleaseFetchData> = stream::iter(child_dirs)
            // By mapping the newly-fetched [child_dirs],
            // we filter out cached values that are no longer present,
            // and add new values not present in [cached].
            .map(async |suite_dir| {
                let Some(prev_cache_value) = release_files.iter().find(|release_file| {
                    // Find matching
                    let release_file_url = release_file.url.as_str();
                    let suite_dir = suite_dir.as_str();
                    release_file_url.starts_with(suite_dir)
                }) else {
                    return release_file::try_fetch_for(suite_dir).await.ok();
                };

                let out = match release_file::cache_refresh(prev_cache_value.url.clone(), cache_time).await.ok()? {
                    NoUpdate => prev_cache_value.clone(),
                    Update(x) => x,
                };

                Some(out)
            })
            .buffered(STREAM_MAX_CONCURRENT)
            .filter_map(future::ready)
            .collect()
            .await;

        if suites.is_empty() {
            return None;
        }

        Some(RepositoryFetchData {
            repository_dir: repository_dir.clone(),
            release_files: suites,
        })
    }
}

mod flat_repository {
    use super::RepositoryFetchData;
    use crate::http::release_file;
    use chrono::Utc;
    use std::borrow::Cow;
    use url::Url;

    pub async fn try_fetch(mut query_url: Url) -> Option<RepositoryFetchData> {
        query_url.path_segments_mut().unwrap().pop_if_empty().push("");
        let release_file = release_file::try_fetch_for(query_url.clone()).await.ok()?;
        Some(RepositoryFetchData {
            repository_dir: query_url,
            release_files: vec![release_file],
        })
    }

    pub async fn cache_refresh<'prev>(
        cached: &'prev RepositoryFetchData,
        cache_time: &chrono::DateTime<Utc>
    ) -> Option<Cow<'prev, RepositoryFetchData>> {
        use crate::http::release_file::CacheRefresh::{NoUpdate, Update};
        let release_file = cached.release_files.first().filter(|_| cached.release_files.len() == 1)?;

        let cache_update = release_file::cache_refresh(release_file.url.clone(), cache_time).await.ok()?;
        Some(
            match cache_update {
                NoUpdate => Cow::Borrowed(cached),
                Update(updated_release_file) => Cow::Owned(
                    RepositoryFetchData {
                        repository_dir: cached.repository_dir.clone(),
                        release_files: vec![updated_release_file],
                    }
                ),
            }
        )
    }
}

pub async fn try_fetch(query_url: Url) -> Option<RepositoryFetchData> {
    // Prefer checking as a structured repository, because otherwise,
    // [flat_repository] would also accept a URL pointing directly to a suite.
    filter_select_first![
        structured_repository::try_fetch(query_url.clone()),
        flat_repository::try_fetch(query_url.clone()),
    ]
}

/// To support idempotency in cache operations, this function
/// returns an owned [`RepositoryFetchData`] even when no update is required.
pub async fn cache_refresh(cached: RepositoryFetchData, cache_time: &chrono::DateTime<Utc>) -> anyhow::Result<RepositoryFetchData> {
    let out = filter_select_first![
        async {
            let result = structured_repository::cache_refresh(&cached, cache_time).await?;
            Some(Cow::Owned(result))
        },
        flat_repository::cache_refresh(&cached, cache_time),
    ]
    .ok_or_else(||
        anyhow!("No repository found")
    )?;
    Ok(match out {
        Cow::Owned(refreshed) => refreshed,
        Cow::Borrowed(_) => cached,
    })
}
