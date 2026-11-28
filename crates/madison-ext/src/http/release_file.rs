use crate::consts::ORDERED_RELEASE_FILE_BASENAMES;
use crate::deb822_transform;
use crate::deb822_transform::release::ReleaseFileRef;
use crate::http::{HTTP_CLIENT, ReqwestByteStream};
use chrono::Utc;
use futures::StreamExt as _;
use futures::stream::FuturesUnordered;
use reqwest::{Response, StatusCode, Url};
use stream_util::async_files::BytesTryStreamExt as _;
use stream_util::try_stream_handler::TryStreamExt as _;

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
fn guess_release_file_urls(parent_dir: &Url) -> impl IntoIterator<Item = Url> {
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
    let file_urls = guess_release_file_urls(&parent_dir);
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
pub async fn cache_refresh(
    release_file: Url,
    cache_time: &chrono::DateTime<Utc>
) -> reqwest::Result<CacheRefresh<ReleaseFetchData>> {
    use CacheRefresh::{NoUpdate, Update};

    let response = HTTP_CLIENT.get(release_file.clone())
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
