use tokio::task::spawn_blocking;
use std::{array, io, iter::once, path::Path};
use url::Position::AfterHost;
use std::fs::File;
use url::Url;
use crate::{cache::open_with_read_lock, transform_deb_822::process_release_file::ReleaseFileRef};
use std::path::PathBuf;

/// Provides configuration for save file paths.
pub struct PathRules {
    /// The directory where package indexes (Packages, Sources)
    /// is cached by hash.
    pub(self) package_dir: PathBuf,

    /// The directory where cache for the master Release file
    /// is stored for each repository ([ReleaseFileCache]).
    pub(self) release_dir: PathBuf,
}

impl<'a> IntoIterator for &'a PathRules {
    type Item = &'a Path;
    type IntoIter = array::IntoIter<Self::Item, 2>;

    fn into_iter(self) -> Self::IntoIter {
        [self.package_dir.as_ref(), self.release_dir.as_ref()].into_iter()
    }
}

pub trait PackageIndexCachePath {
    fn hash_to_path(&self, hash: &str) -> PathBuf;
    fn ref_to_path(&self, package_index_ref: ReleaseFileRef) -> PathBuf {
        self.hash_to_path(&package_index_ref.hash)
    }
}

impl PackageIndexCachePath for PathRules {
    fn hash_to_path(&self, hash: &str) -> PathBuf {
        self.package_dir.join(hash)
    }
}

pub trait ReleaseFileCachePath {
    fn repo_url_to_path(&self, repo_url: &Url) -> PathBuf;

    /// Find any repo cache file whose repository URL
    /// overlaps with the provided URL.
    /// 
    /// Returns the found file's path and an opened handle with a 
    /// read lock, preventing writes. As long as potentially
    /// concurrent unlinks of the file acquire a write (exclusive)
    /// lock first, they will have to wait until this function's
    /// caller drops this read lock.
    /// 
    /// Also returns a URL from the portion of the input URL that
    /// overlapped with the found file's path.
    async fn try_find_and_open(&self, repo_url: &Url) -> io::Result<Option<(PathBuf, File, Url)>>;
}

const DIST: &str = "dist";

impl ReleaseFileCachePath for PathRules {
    fn repo_url_to_path(&self, mut repo_url: Url) -> PathBuf {
        strip_release_file_basename(&mut repo_url);

        self.release_dir
        .join(repo_url.host_str().unwrap_or_default())
        .join( repo_url.path().trim_end_matches('/'))
    }

    async fn try_find_and_open(&self, repo_url: &Url) -> io::Result<Option<(PathBuf, File, Url)>> {
        let mut path = self.release_dir.join(repo_url.host_str().unwrap());
        let mut found_url = Url::parse(&repo_url[..AfterHost]).unwrap();
        let mut path_components = repo_url.path_segments().unwrap()
            .chain(once(DIST))
            .map(Into::into)
            .collect::<Vec<String>>()
            .into_iter();

        spawn_blocking(move || {
            loop {
                if !path.exists() {
                    break;
                }
            
                if let Ok(file) = open_with_read_lock(&path) && !path.is_dir() {
                    return Ok(Some((path, file, found_url)));
                }

                let Some(segment) = path_components.next() else { 
                    break;
                };
                found_url.path_segments_mut().unwrap().push(&segment);
                path.push(segment);
            }
        
            Ok(None)
        }).await?
    }
}
