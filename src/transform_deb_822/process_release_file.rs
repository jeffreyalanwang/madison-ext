use futures::Stream;
use reqwest::Url;

mod strip_inrelease_metadata;
mod release_file_ref;
mod select_first_checksums_item;
mod strip_release_file_basename;
mod select_package_index_files;

use crate::transform_deb_822::parse_deb_822::parse_deb_822_lines;
use strip_release_file_basename::strip_release_file_basename;
use select_first_checksums_item::select_first_checksums_item;
use strip_inrelease_metadata::strip_inrelease_metadata;
use select_package_index_files::select_package_index_files;

pub use release_file_ref::ReleaseFileRef;

/// Read the repository's top-level Release or InRelease file;
/// extracts the full URLs and file hashes specified, using
/// the first file hash algorithm listed in the file. 
/// Finally, they are filtered to only the package index files.
///
/// # Arguments
/// * file: The exact contents of the Release or InRelease file,
///     as a Stream of lines.
/// * url: The URL of the Release file or its parent directory.
///
/// Returns empty if none were found.
pub async fn release_file_lines_to_package_index_refs(
    file: impl Stream<Item = String>,
    mut url: Url,
) -> Vec<ReleaseFileRef> {
    strip_release_file_basename(&mut url);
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

    select_package_index_files(entries, |x| &x.url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{file_to_async_lines, unpack_data_file};

    #[tokio::test]
    async fn yields_any_values() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result: Vec<_> = release_file_lines_to_package_index_refs(
            inrelease_file_lines,
            source_url,
        ).await.into_iter().collect();

        println!("{:#?}", result);
        assert!(!result.is_empty())
    }

    #[tokio::test]
    async fn urls_processed_correctly() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result = release_file_lines_to_package_index_refs(
            inrelease_file_lines,
            source_url,
        ).await;

        assert!(result.iter().any(|x| 
            x.url.as_str() == "https://deb.debian.org/debian/dists/trixie/contrib/source/Sources.xz"
        ));
    }
}
