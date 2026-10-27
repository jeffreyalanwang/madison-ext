use std::fmt::Debug;
use std::pin::Pin;
use std::sync::LazyLock;
use std::task::{Context, Poll, ready};
use futures::{Stream, TryStream};
use pin_project::pin_project;
use reqwest::Client;
use reqwest::{Response, StatusCode, Url};

use crate::orphans::response_ext::ResponseExt;
use crate::orphans::select_package_index_files::select_package_index_files;
use crate::orphans::try_stream_handler::with_handled_stream;
use crate::parse::process_release_file::process_release_file_lines;
use crate::parse::process_release_file::ReleaseFileRef;

static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(|| reqwest::Client::default());

const DIST_WITH_TRAILING_SLASH: &str = "dist/";
const PREFERRED_RELEASE_FILE_BASENAMES: [&str; 2] = ["Release", "InRelease"];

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
fn guess_dir_containing_release_file(mut url: Url) -> impl IntoIterator<Item = Url> {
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
fn possible_release_file_urls(parent_dir_candidates: impl IntoIterator<Item = Url>) -> impl IntoIterator<Item = Url> {
    parent_dir_candidates.into_iter().flat_map(|parent_dir| {
        debug_assert!(parent_dir.as_str().ends_with('/'));
        PREFERRED_RELEASE_FILE_BASENAMES.map(|basename| 
            parent_dir.join(basename).unwrap()
        )
    })
}

/// Ignores the return value if an error with type `reqwest::Error` was 
/// returned by the response byte stream while processing.
async fn try_fetch_and_process_release_file(url: Url) -> Result<Vec<ReleaseFileRef>, reqwest::Error> {
    let http_result = HTTP_CLIENT.get(url.clone())
        .send()
        .await
        .and_then(Response::error_for_status)
        .map(ResponseExt::lines);

    let file_list = match http_result {
        Err(error) => Err(error),
        Ok(lines_try_stream) =>
            with_handled_stream(
                lines_try_stream,
                async |st| 
                    process_release_file_lines(st, url).await
            ).await,
    };

    match file_list {
        Err(error) => {
            if error.status() == Some(StatusCode::NOT_FOUND) {
                Ok(Vec::new())
            } else {
                Err(error)
            }
        },
        Ok(file_list) => Ok(
            select_package_index_files::<ReleaseFileRef, _, _>(file_list, |x| &x.url)
        ),
    }
}
