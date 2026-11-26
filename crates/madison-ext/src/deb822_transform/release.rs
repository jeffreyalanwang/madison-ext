//! Utilities for the top-level Release file of a suite
//! (or the repository itself in flat repository format).

use std::fmt;

use futures::Stream;
use reqwest::Url;

use select_first_checksums_item::select_first_checksums_item;
use select_package_index_files::select_package_index_files;
use strip_inrelease_metadata::strip_inrelease_metadata;
use strip_release_file_basename::strip_release_file_basename;

use crate::deb822_transform;

/// Represents a file specified to exist by a Release file.
/// 
/// Used to keep track of `Packages`/`Sources` index files.
///
/// See [ReleaseFileRef::from_entry].
#[derive(Clone, PartialEq, Eq)]
pub struct ReleaseFileRef {
    pub hash: String,
    pub url: Url,
}

impl fmt::Debug for ReleaseFileRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReleaseFileRef")
        .field("hash", &self.hash)
        .field("url", &self.url.as_str())
        .finish()
    }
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
///   as a Stream of lines.
/// * url: The URL of the Release file or its parent directory.
///
/// Returns empty if none were found.
pub async fn extract_package_index_refs(
    file: impl Stream<Item = String>,
    url: Url,
) -> Vec<ReleaseFileRef> {
    let url = strip_release_file_basename(url);
    let file = strip_inrelease_metadata(file);
    let document = deb822_transform::parse::parse_lines(file);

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
    use test_fixtures::{data_file::file_to_async_lines, unpack_data_file};

    #[tokio::test]
    #[test_log::test]
    async fn yields_any_values() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result: Vec<_> = extract_package_index_refs(
            inrelease_file_lines,
            source_url,
        ).await.into_iter().collect();

        log::info!("{result:#?}");
        assert!(!result.is_empty())
    }

    #[tokio::test]
    #[test_log::test]
    async fn urls_processed_correctly() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            source_url: Url, |url: String| url.parse().unwrap();
        );

        let result = extract_package_index_refs(
            inrelease_file_lines,
            source_url,
        ).await;

        assert!(result.iter().any(|x| 
            x.url.as_str() == "https://deb.debian.org/debian/dists/trixie/contrib/source/Sources.xz"
        ));
    }
}

mod strip_inrelease_metadata {
    use futures::{Stream, StreamExt};
    use std::future;

    /// If this is an InRelease file, extract the actual data portion.
    /// Transforms a stream of lines into a stream of lines,
    /// excluding the header and footer in the output.
    pub fn strip_inrelease_metadata(file: impl Stream<Item = String>) -> impl Stream<Item = String> {
        const INRELEASE_MSG_HEADER: &str = "-----BEGIN PGP SIGNED MESSAGE-----";
        const INRELEASE_MSG_FOOTER: &str = "-----BEGIN PGP SIGNATURE-----";
        
        file.skip_while(|line| future::ready(line == INRELEASE_MSG_HEADER))
            .take_while(|line| future::ready(line != INRELEASE_MSG_FOOTER))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use test_fixtures::{data_file::file_to_async_lines, unpack_data_file};

        #[tokio::test]
        #[test_log::test]
        async fn strips_gpg_data() {
            unpack_data_file!(
                inrelease_file_lines, "InRelease", file_to_async_lines;
                message_line_count: usize;
            );

            let actual_count = strip_inrelease_metadata(inrelease_file_lines)
                .inspect(|s| log::info!("{s}"))
                .count().await;
            assert_eq!(actual_count, message_line_count);
        }
    }
}

mod select_first_checksums_item {
    use crate::{consts::RELEASE_FILE_SUM_KEYS, Deb822Entry, Deb822Value};
    use futures::Stream;
    use std::pin::pin;
    use stream_find::StreamFind;

    /// Select the first [Deb822Value::Entries] value from a Release file stream
    /// providing file checksums of any algorithm.
    pub async fn select_first_checksums_item(
        release_file: impl Stream<Item = Deb822Entry>,
    ) -> Option<Vec<Vec<String>>> {

        pin!(release_file)
        .find_map(async |(key, value)| {
            if RELEASE_FILE_SUM_KEYS.contains(&&*key)
                && let Deb822Value::Entries(entries) = value
            {
                Some(entries)
            } else {
                None
            }
        })
        .await

    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::deb822_transform::parse::parse_lines;
        use test_fixtures::{data_file::file_to_async_lines, unpack_data_file};

        #[tokio::test]
        #[test_log::test]
        async fn finds_first_value() {
            unpack_data_file!(
                document, "Release", |file| parse_lines(file_to_async_lines(file));
                first_sum_type_len: usize;
            );

            let result = select_first_checksums_item(document)
                .await
                .unwrap(); // empty vector if we couldn't find

            log::info!("{result:#?}");
            assert!(!result.is_empty());
            for entry in result {
                assert_eq!(entry.len(), 3);
                assert_eq!(entry[0].len(), first_sum_type_len);
            }
        }
    }
}

mod strip_release_file_basename {
    use crate::consts::ORDERED_RELEASE_FILE_BASENAMES;
    use reqwest::Url;

    /// Must return a value with a trailing slash
    /// (to indicate that it is a directory).
    pub fn strip_release_file_basename(mut url: Url) -> Url {
        if let Some(basename) = url.path_segments().unwrap().next_back()
            && ORDERED_RELEASE_FILE_BASENAMES.contains(&basename)
        {
            url.path_segments_mut().unwrap().pop();
        }

        // add trailing slash
        url.path_segments_mut().unwrap()
            .pop_if_empty()
            .push(""); 

        url
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use reqwest::Url;

        #[test]
        fn strips_filename() {
            let url = Url::parse("https://deb.debian.org/debian/dists/trixie/InRelease").unwrap();
            let result = strip_release_file_basename(url);
            assert_eq!(result.as_str(), "https://deb.debian.org/debian/dists/trixie/");
        }

        #[test]
        fn does_not_strip_dir() {
            let url = Url::parse("https://deb.debian.org/debian/dists/trixie/").unwrap();
            let result = strip_release_file_basename(url);
            assert_eq!(result.as_str(), "https://deb.debian.org/debian/dists/trixie/");
        }
    }
}

mod select_package_index_files {
    use crate::consts::{PACKAGE_INDEX_FILE_STEMS, SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS};
    use reqwest::Url;
    use std::collections::HashMap;

    /// Returns a priority for the basename's extension (lower is better)
    /// and the extension (including any period).
    /// Returns [None] if basename did not match a possible package index file.
    fn find_extension_priority(basename: &str) -> Option<(usize, &str)> {
        PACKAGE_INDEX_FILE_STEMS.iter().find_map(|stem|
            SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS.iter().enumerate().find_map(|(i, &extension)|
                if basename == format!("{}{}", stem, extension) {
                    Some((i, extension))
                } else {
                    None
                }
            )
        )
    }

    /// Returns [None] if not a possible package index file.
    fn key_and_priority(url: &Url) -> Option<(&str, usize)> {
        // Do not include e.g. "non-free-firmware/debian-installer/binary-s390x/Packages"
        if url.path_segments()?.any(|segment| segment == "debian-installer") {
            return None
        }

        let basename = url.path_segments()?.next_back()?;
        let (priority, extension) = find_extension_priority(basename)?;

        let href_without_extension = 
            if extension.is_empty() {
                url.as_str()
            } else {
                let href = url.as_str();
                let index = href.find(extension)?;
                &href[..index]
            };
        Some((href_without_extension, priority))
    }

    // Filter to only {PACKAGE_INDEX_FILE_STEMS[*]}{SUPPORTED_FILE_EXTENSIONS[*]}
    // (selecting the first of any available file extension).
    pub fn select_package_index_files<T, It, F>(entries: It, url_selector: F) -> Vec<T> 
    where 
        It: IntoIterator<Item = T>,
        F: for<'a> Fn(&'a T) -> &'a Url,
    {
        let mut hashmap = HashMap::<String, (usize, T)>::new(); // key: dir + stem

        for obj in entries.into_iter() {
            let Some((key, priority)) = key_and_priority(url_selector(&obj)) 
                else { continue };

            if let Some((existing_priority, _)) = hashmap.get(key) 
                    && *existing_priority < priority // i.e. existing is better
            {
                continue;
            }

            hashmap.insert(key.into(), (priority, obj));
        }
        
        hashmap.into_values().map(|(_, obj)| obj).collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use test_fixtures::{data_file::file_to_lines, unpack_data_file};

        #[tokio::test]
        #[test_log::test]
        async fn finds_and_prioritizes() {
            unpack_data_file!(
                entries: Vec<Url>, "package_index_file_urls.txt", |file| {
                    file_to_lines(file)
                    .iter().map(|x| x.parse().unwrap())
                    .collect()
                };
            );

            let result = select_package_index_files(entries, |x| x);
            
            for x in &result { log::info!("{}", x.as_str()) };

            assert!(!result.is_empty());
            for item in &result {
                assert!(item.as_str().ends_with(".xz"))
            }
            assert!(
                result.iter().any(|x|
                    x.as_str().ends_with("Sources.xz")
                )
            );
        }
    }
}