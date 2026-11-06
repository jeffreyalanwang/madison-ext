use futures::Stream;
use reqwest::Url;
use struct_to_enum::FieldName;
use strum::IntoStaticStr;
use crate::transform_deb_822::parse_deb_822::parse_deb_822_lines;

mod strip_inrelease_metadata;
mod select_first_checksums_item;
mod strip_release_file_basename;
mod select_package_index_files;

use strip_release_file_basename::strip_release_file_basename;
use select_first_checksums_item::select_first_checksums_item;
use strip_inrelease_metadata::strip_inrelease_metadata;
use select_package_index_files::select_package_index_files;

/// Represents a file specified to exist by a Release file.
/// 
/// Used to keep track of `Packages`/`Sources` index files.
///
/// See [ReleaseFileRef::from_entry].
#[derive(Debug, Clone, FieldName)]
#[stem_name_derive(IntoStaticStr)]
pub struct ReleaseFileRef {
    pub hash: String,
    pub url: Url,
}

impl ReleaseFileRef {
    /// Returns none if invalid.
    ///
    /// Example source row:
    /// ```
    ///  3e498904a30e240573dac8ddac594e6f  1961125 contrib/Contents-all
    /// ```
    fn from_entry(parent_dir_url: &Url, entry: &[String]) -> Option<Self> {
        if let [hash, _size, path] = entry {
            debug_assert!(parent_dir_url.as_str().ends_with("/"));
            debug_assert!(!path.starts_with("/"));
            Some(Self {
                hash: hash.into(),
                url: parent_dir_url.join(path).unwrap(),
            })
        } else {
            None
        }
    }

    /// Filters out invalid entries.
    /// See [ReleaseFileRef::from_entry].
    pub(super) fn from_entries(parent_dir_url: &Url, entries_raw: impl IntoIterator<Item = Vec<String>>) -> impl Iterator<Item = ReleaseFileRef> {
        entries_raw
            .into_iter()
            .filter_map(|entry|
                ReleaseFileRef::from_entry(parent_dir_url, entry.as_slice())
            )
    }
}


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
pub async fn map_and_filter_package_index_refs(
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
    use crate::util::test_fixtures::{file_to_async_lines, unpack_data_file};

    #[tokio::test]
    async fn yields_any_values() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result: Vec<_> = map_and_filter_package_index_refs(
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

        let result = map_and_filter_package_index_refs(
            inrelease_file_lines,
            source_url,
        ).await;

        assert!(result.iter().any(|x| 
            x.url.as_str() == "https://deb.debian.org/debian/dists/trixie/contrib/source/Sources.xz"
        ));
    }
}
