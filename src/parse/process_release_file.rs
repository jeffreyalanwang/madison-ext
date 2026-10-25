use futures::Stream;
use reqwest::Url;

mod strip_release_file_basename;
mod strip_inrelease_metadata;
mod release_file_ref;
mod select_first_checksums_item;
mod select_package_index_files;

use select_first_checksums_item::select_first_checksums_item;
use strip_inrelease_metadata::strip_inrelease_metadata;
use strip_release_file_basename::strip_release_file_basename;
use select_package_index_files::select_package_index_files;
use release_file_ref::ReleaseFileRef;
use crate::parse::parse_deb_822::parse_deb_822_lines;

/// Read the repository's top-level Release or InRelease file;
/// extracts the full URLs and file hashes for the package
/// index files.
///
/// # Arguments
/// * file: The exact contents of the Release of InRelease file,
///     as a Stream of lines.
/// * url: The URL of the Release file or its parent directory.
///
/// Returns empty vector if none were found.
pub async fn process_release_file_lines(
    file: impl Stream<Item = String>,
    url: Url,
) -> Vec<ReleaseFileRef> {
    let url = {
        let mut url = url.clone();
        strip_release_file_basename(&mut url);
        url
    };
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

    let entries_filtered = select_package_index_files(entries, |obj| &obj.url);

    entries_filtered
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

        let result = process_release_file_lines(
            inrelease_file_lines,
            source_url,
        ).await;

        println!("{:#?}", result);
        assert!(!result.is_empty())
    }

    #[tokio::test]
    async fn urls_processed_correctly() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result = process_release_file_lines(
            inrelease_file_lines,
            source_url,
        ).await;

        assert!(result.iter().any(|x| 
            x.url.as_str() == "https://deb.debian.org/debian/dists/trixie/contrib/source/Sources.xz"
        ));

        assert!(!result.iter().any(|x| 
            x.url.as_str() == "https://deb.debian.org/debian/dists/trixie/contrib/Contents-all"
        ));
    }
}
