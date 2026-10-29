use reqwest::Url;
use serde::{Deserialize, Serialize};

/// Represents a file specified to exist by a Release file.
/// 
/// Used to keep track of `Packages`/`Sources` index files.
///
/// See [ReleaseFileRef::from_entry].
#[derive(Debug, Clone, Serialize, Deserialize)]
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
