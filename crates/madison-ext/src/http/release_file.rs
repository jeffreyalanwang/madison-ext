use chrono::Utc;
use crate::deb822_transform;
use crate::deb822_transform::release::ReleaseFileRef;
use crate::http::{ReqwestByteStream, HTTP_CLIENT};
use futures::StreamExt as _;
use futures::stream::FuturesUnordered;
use reqwest::{Response, StatusCode, Url};
use stream_util::async_files::BytesTryStreamExt as _;
use stream_util::try_stream_handler::TryStreamExt as _;
use crate::consts::ORDERED_RELEASE_FILE_BASENAMES;

/// Process the body of a GET request for a `Release`/`InRelease` file.
async fn process_fetch(url: Url, bytes_stream: impl ReqwestByteStream) -> reqwest::Result<Vec<ReleaseFileRef>> {
    bytes_stream.lines().try_consume(|st|
        deb822_transform::release::extract_package_index_refs(st, url)
    ).await
}

/// Return a list of [Url]s (in preferred order)
/// which might point to the `Release`/`InRelease` file
/// inside the given parent directory.
///
/// `parent_dir` must end in a trailing slash.
fn guess_release_file_urls(parent_dir: Url) -> impl IntoIterator<Item = Url> {
    debug_assert!(parent_dir.as_str().ends_with('/'));
    ORDERED_RELEASE_FILE_BASENAMES.map(|basename|
        parent_dir.join(basename).unwrap()
    )
}

#[derive(Debug, Clone)]
pub struct ReleaseFetchData {
    pub url: Url,
    pub package_index_refs: Vec<ReleaseFileRef>,
}

/// Fetch at an exact url.
async fn fetch_single(release_file: Url) -> reqwest::Result<ReleaseFetchData> {
    let response = HTTP_CLIENT.get(release_file.clone())
        .send()
        .await
        .and_then(Response::error_for_status)?;

    let package_index_refs = process_fetch(release_file.clone(), response.bytes_stream()).await?;

    Ok(
        ReleaseFetchData {
            url: release_file,
            package_index_refs,
        }
    )
}

/// Fetch the release file and return the results.
///
/// If the given directory does not contain a Release file,
/// return any errors received. This may be empty if Release files
/// were received but contained no useful data.
///
/// `parent_dir` must end in a trailing slash.
pub async fn try_fetch_for(parent_dir: Url) -> Result<ReleaseFetchData, Vec<reqwest::Error>> {
    let file_urls = guess_release_file_urls(parent_dir);
    let mut stream: FuturesUnordered<_> = file_urls.into_iter().map(fetch_single).collect();

    let mut errors = Vec::new();
    while let Some(result) = stream.next().await {
        match result {
            Err(err) => errors.push(err),
            Ok(x) if x.package_index_refs.is_empty() => {}, // pass
            Ok(x) => return Ok(x),
        }
    }

    Err(errors)
}

pub enum CacheRefresh<T> {
    NoUpdate,
    Update(T),
}

impl<T> CacheRefresh<T> {
    pub fn unwrap_or_else<F>(self, f: F) -> T
    where
        F: FnOnce() -> T,
    {
        use CacheRefresh::*;
        match self {
            NoUpdate => f(),
            Update(x) => x,
        }
    }
}

pub async fn cache_refresh(
    release_file: Url,
    cache_time: &chrono::DateTime<Utc>
) -> reqwest::Result<CacheRefresh<ReleaseFetchData>> {
    use CacheRefresh::*;

    let response = HTTP_CLIENT.get(release_file)
        .header("If-Modified-Since", cache_time.to_rfc2822())
        .send()
        .await
        .and_then(Response::error_for_status)?;

    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(NoUpdate);
    }

    let package_index_refs = process_fetch(
        release_file.clone(),
        response.bytes_stream()
    ).await?;

    Ok(Update(
        ReleaseFetchData {
            url: release_file,
            package_index_refs,
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::assert_matches;

    static DISTS_PARENT_URL: &str = "https://deb.debian.org/debian";

    #[test]
    fn test_guess_dir_containing_release_file() {
        let result = guess_dir_containing_release_file(DISTS_PARENT_URL.parse().unwrap());

        assert!(result.into_iter().any(|url| url.as_str() == "https://deb.debian.org/debian/dists/"));
    }

    #[test]
    fn test_guess_release_file_urls() {
        let result: Vec<_> = guess_release_file_urls(DISTS_PARENT_URL.parse().unwrap()).into_iter().collect();

        assert!(result.iter().any(|url| url.as_str() == "https://deb.debian.org/debian/dists/Release"));
        assert!(result.iter().any(|url| url.as_str() == "https://deb.debian.org/debian/dists/InRelease"));
    }

    #[tokio::test]
    async fn test_try_fetch_and_process_release_file() {
        let result = try_fetch_and_process_release_file("https://deb.debian.org/debian/dists/Release".parse().unwrap()).await;

        assert_matches!(result, ReleaseCacheResult::Ok(_));
    }

    #[tokio::test]
    async fn integration_test() {
        let result = try_find_and_fetch(DISTS_PARENT_URL.parse().unwrap()).await;

        assert_matches!(result, ReleaseCacheResult::Ok(_));
    }
}
