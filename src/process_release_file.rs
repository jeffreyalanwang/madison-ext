use crate::parse_deb_822::parse_deb_822_lines;
use futures::{Stream, StreamExt};
use reqwest::Url;
use stream_find::StreamFind;

mod strip_release_file_basename;
mod strip_inrelease_metadata;
mod release_file_ref;
mod select_first_checksums_item;
mod select_package_index_files;

use crate::process_release_file::select_first_checksums_item::select_first_checksums_item;
use crate::process_release_file::strip_inrelease_metadata::strip_inrelease_metadata;
use crate::process_release_file::strip_release_file_basename::strip_release_file_basename;
pub use release_file_ref::ReleaseFileRef;

/// Read the repository's top-level Release or InRelease file.
///
/// # Arguments
/// * file: The exact contents of the Release of InRelease file,
///     as a Stream of lines.
/// * url: The URL of the Release file or its parent directory.
///
/// Returns empty vector if none were found.
pub async fn process_release_file(
    file: impl Stream<Item = String>,
    url: Url,
) -> Vec<ReleaseFileRef> {
    let url = strip_release_file_basename(url);
    let file = strip_inrelease_metadata(file);

    let document = parse_deb_822_lines(file);

    // Select just the checksum list.
    // ex) ``` # ...
    // MD5Sum:
    //  3e498904a30e240573dac8ddac594e6f  1961125 contrib/Contents-all
    // ```
    let entries_raw = select_first_checksums_item(document)
        .await
        .unwrap_or_default(); // empty vector if we couldn't find

    let entries = ReleaseFileRef::from_entries(&url, entries_raw);

    let entries_filtered = select_package_index_files::select_package_index_files(entries);

    entries_filtered
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::data_file;
    use futures::AsyncBufReadExt;
    use futures::io::BufReader;
    use serde_value::Value;

    #[tokio::test]
    async fn it_works() {
        let (metadata, inrelease_file) = data_file("InRelease").await.unwrap();
        let source_url = if let Value::String(ref s) = metadata["source_url"] {
            Url::parse(s).unwrap()
        } else {
            panic!("Expected source_url to be a string")
        };
        let inrelease_file_lines = BufReader::new(inrelease_file).lines().filter_map(async |x| x.ok());

        let result = process_release_file(
            inrelease_file_lines,
            source_url,
        ).await;

        println!("{:#?}", result);
        assert!(!result.is_empty())
    }
}
