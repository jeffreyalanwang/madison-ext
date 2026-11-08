use self::ReleaseCacheResult::*;
use crate::consts::{DIST_WITH_TRAILING_SLASH, ORDERED_RELEASE_FILE_BASENAMES};
use crate::http::etag::select_etag;
use crate::http::{HTTP_CLIENT, ReqwestByteStream};
use crate::transform_deb_822::process_release_file::ReleaseFileRef;
use crate::transform_deb_822::process_release_file::map_and_filter_package_index_refs;
use crate::util::async_files::BytesTryStreamExt as _;
use crate::util::try_stream_handler::TryStreamExt;
use futures::stream::FuturesUnordered;
use reqwest::{Response, StatusCode, Url};
use stream_find::StreamFind;

/// Result for use when querying a master Release file's cache file.
pub enum ReleaseCacheResult<T, E = anyhow::Error> {
    Ok(T),
    NotARepository,
    Err(E)
}

impl<T, E> ReleaseCacheResult<T, E> {
    pub fn map<R>(self, f: impl FnOnce(T) -> R) -> ReleaseCacheResult<R, E> {
        use ReleaseCacheResult::*;
        match self {
            Ok(t) => Ok(f(t)),
            NotARepository => NotARepository,
            Err(e) => Err(e),
        }
    }
}

/// Return a list of [Url]s that might be the parent directory
/// of the top-level `Release` file for the repository.
/// (which can be structured or flat).
/// 
/// All return values are modified to have a trailing slash.
/// 
/// Returns vec of length 2-5:
///     $url, $url/dist/, 
///     [$parent_dir_url, $parent_dir_url/dist/], 
///     $longest_parent_or_grandparent_dir_url/dist
fn guess_dir_containing_release_file(url: Url) -> impl IntoIterator<Item = Url> {
    let url_and_parent = 
        if let Some(basename) = url.path_segments().unwrap().last() 
            && !basename.is_empty() 
        {
            let mut vec = vec![url.clone(), url];
            vec[0].path_segments_mut().unwrap().push("");
            vec[1].path_segments_mut().unwrap()
                .pop()
                .push("");
            vec
        } else {
            vec![url] // definitely has a trailing slash
        };

    let trailer = {
        // Select the shorter of the 2 urls. 
        // The parent url, if we have one, is shorter than child.
        let shortest_url = url_and_parent.last().unwrap(); 
        let mut clone = shortest_url.clone();
        clone.path_segments_mut().unwrap()
            .pop_if_empty().pop() // make sure we return something shorter than our base
            .pop_if_empty().push(""); // ensure trailing slash
        debug_assert!(clone.path().ends_with('/'));
        
        let to_find = DIST_WITH_TRAILING_SLASH;
        if let Some(found_idx) = clone.path().rfind(to_find) {
            let inclusive_size = found_idx + to_find.len();
            let slice = clone.path()[..inclusive_size].to_string();
            clone.set_path(&slice);
            Some(clone)
        } else {
            None
        }
    };
    let expanded_set = url_and_parent.into_iter()
        .flat_map(|x| {
            let y = x.join(DIST_WITH_TRAILING_SLASH).unwrap();
            [x, y]
        })
        .chain(trailer);

    return expanded_set;
}

/// Return a list of [Url]s (in preferred order)
/// which might point to the `Release`/`InRelease` file
/// inside the given parent directory.
/// 
/// `parent_dir` must end in a trailing slash.
fn guess_release_file_urls(url: Url) -> impl IntoIterator<Item = Url> {
    let parent_dir_candidates = guess_dir_containing_release_file(url);

    parent_dir_candidates.into_iter().flat_map(|parent_dir| {
        debug_assert!(parent_dir.as_str().ends_with('/'));
        ORDERED_RELEASE_FILE_BASENAMES.map(|basename| 
            parent_dir.join(basename).unwrap()
        )
    })
}

pub struct ReleaseFetchData { 
    pub url: Url, 
    pub etag: Option<String>, 
    pub package_index_files: Vec<ReleaseFileRef>,
}

pub async fn process_fetch(url: Url, bytes_stream: impl ReqwestByteStream) -> ReleaseCacheResult<Vec<ReleaseFileRef>, reqwest::Error> {
    match bytes_stream.lines().try_consume(|st|
        map_and_filter_package_index_refs(st, url)
    ).await {
        Result::Err(error) => {
            Err(error)
        }
        Result::Ok(vec) if vec.is_empty() => {
            NotARepository
        }
        Result::Ok(vec) => {
            Ok(vec)
        }
    }
}

/// Ignores the return value if an error with type `reqwest::Error` was 
/// returned by the response byte stream while processing.
async fn try_fetch_and_process_release_file(url: Url) -> ReleaseCacheResult<ReleaseFetchData, reqwest::Error> {
    let http_result = HTTP_CLIENT.get(url.clone())
        .send()
        .await
        .and_then(Response::error_for_status);

    let response = match http_result {
        
        Result::Ok(response) => response,

        Result::Err(error) 
            if let Some(status) = error.status() 
            && status == StatusCode::NOT_FOUND 
        => {
            return NotARepository
        },

        Result::Err(error) => {
            return Err(error)
        },

    };

    let etag = select_etag(response.headers()).map(ToOwned::to_owned);
    let bytes_stream = response.bytes_stream();
    
    process_fetch(url.clone(), bytes_stream).await.map(|package_index_files|
        ReleaseFetchData {
            url,
            etag, 
            package_index_files,
        }
    )
}

/// Try to find the base URL for the release file; if possible,
/// fetch its release file and return the results.
pub async fn try_find_and_fetch(url: Url) -> ReleaseCacheResult<ReleaseFetchData, reqwest::Error> {
    let file_urls = guess_release_file_urls(url);
    let results = file_urls.into_iter().map(try_fetch_and_process_release_file);
    
    let mut any_were_empty = false;
    let mut first_error = None;
    let first_ok = results
        .collect::<FuturesUnordered<_>>()
        .find_map(async |result| {
            match result {
                Ok { .. } => Some(result),
                NotARepository => {
                    any_were_empty = true;
                    None
                }
                Err(err) => {
                    first_error.get_or_insert(err);
                    None
                }
            }
        })
        .await;

    first_ok.unwrap_or_else(|| {
        if any_were_empty {
            NotARepository
        } else if let Some(error) = first_error {
            Err(error)
        } else {
            NotARepository
        }
    })
}