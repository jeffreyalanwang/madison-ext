use core::slice;
use std::{any::Any, array::IntoIter, fmt::Debug, fs::File, iter::zip, os::fd::OwnedFd};
use reqwest::{IntoUrl, Url};
use tokio::spawn;

use crate::{cache::{path_rules::{PackageIndexCachePath, PathRules}, release_file_cache}, collection_coords::CollectionFilter, transform_deb_822::process_release_file::ReleaseFileRef};

#[cfg(test)]
mod test_fixtures;
mod transform_deb_822;
mod orphans;
mod http;
mod cache;
mod collection_coords;

fn main() {
    println!("Hello, world!");
}

#[derive(Debug, Clone)]
struct SuggestArgs<const ALLOW_NETWORK_REQUEST: bool> {
    url: Url,
    suite: String,
    component: String,
    architecture: String,
    package_name: String,
}

enum Suggestable {
    Suite, Component, Architecture, PackageName
}

#[derive(Debug, Clone)]
struct RunArgs {
    url: Url,
    sca: CollectionFilter,
    package_names: Vec<String>,
    source_and_binary: bool,
}

fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(_args: SuggestArgs<ALLOW_NETWORK_REQUESTS>, _suggest: Suggestable) {
    
}

// fn run(_args: RunArgs) {
//     ensure_package_index_files()
//     exec_madison()
//     // note that file descriptors are dropped by end of this scope
// }

/// Result for use when querying a master Release file's cache file.
enum ReleaseCacheResult<T, E = Box<dyn core::error::Error>> {
    Ok(T),
    NotARepository,
    Err(E)
}

impl<T, E> ReleaseCacheResult<T, E> {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok { .. })
    }

    fn map<R>(self, f: impl FnOnce(T) -> R) -> ReleaseCacheResult<R, E> {
        match self {
            ReleaseCacheResult::Ok(t) => ReleaseCacheResult::Ok(f(t)),
            ReleaseCacheResult::NotARepository => ReleaseCacheResult::NotARepository,
            ReleaseCacheResult::Err(e) => ReleaseCacheResult::Err(e),
        }
    }

    pub fn from_map_err<FromE, F>(from: Result<T, FromE>, f: F) -> Self
    where
        F: FnOnce(FromE) -> Option<E>
    {
        match from {
            Result::Ok(t) => ReleaseCacheResult::Ok(t),
            Result::Err(e) => match f(e) {
                None => ReleaseCacheResult::NotARepository,
                Some(e) => ReleaseCacheResult::Err(e),
            }
        }
    }
}

impl<T, E> From<Result<Option<T>, E>> for ReleaseCacheResult<T, E> {
    fn from(value: Result<Option<T>, E>) -> Self {
        match value {
            Result::Ok(Some(t)) => ReleaseCacheResult::Ok(t),
            Result::Ok(None) => ReleaseCacheResult::NotARepository,
            Result::Err(e) => ReleaseCacheResult::Err(e),
        }
    }
}

impl<T, E> From<ReleaseCacheResult<T, E>> for Result<Option<T>, E> {
    fn from(value: ReleaseCacheResult<T, E>) -> Self {
        match value {
            ReleaseCacheResult::Ok(t) => Result::Ok(Some(t)),
            ReleaseCacheResult::NotARepository => Result::Ok(None),
            ReleaseCacheResult::Err(e) => Result::Err(e),
        }
    }
}

// Get a [ReleaseFileRef] for each package index file that
// is available from the repository at `url`.
fn ensure_package_index_file_infos(url: Url) -> Result<impl IntoIterator<Item = ReleaseFileRef>, RepositoryFetchError> {
    
}

// Return an opened file descriptor pointing to the file.
// If it does not exist, acquire a write lock to its corresponding 
// local path and, once acquired, fetch it (unless another 
// thread/process has already fetched it in the meantime).
// fn F(file_info: ReleaseFileRef) -> OwnedFd;

/// Given a repository URL, return a collection of file descriptors
/// to local copies of the repository's available package index files,
/// filtered by the provided criteria.
/// 
/// The file descriptors are open, read-only, and allow concurrent
/// unlink by another thread/process, allowing our read access to 
/// continue until we close the file.
// async fn ensure_package_index_files(path_rules: PathRules, url: Url, filters: CollectionFilter) -> Result<Vec<OwnedFd>, RepositoryFetchError> {
    
    // Get a read lock on the main index file.
    // With the read lock held, filter the files it points to
    // and get a read lock on those, if they exist.
    // Fetch the ones that don't exist yet, then release the lock.

    // release_file_cache::acquire(path_rules, url).await?;

    // let (package_index_file_infos, release_file_cache_path, _guard): (Vec<ReleaseFileRef>, PathBuf, _) = ensure_package_index_file_infos(url)?;
        
    // Filter using args.suite, args.component, args.architecture
    // let filtered = package_index_file_infos.into_iter().filter(|index_file| collection_coords::matches(filters, index_file));

    // open each, 
    // filtered.map(|x| {
    //     let path = path_rules.ref_to_path(x);
        
    // })

    // F() // fetch the rest

    // return opened FDs (already allow concurrent allow delete
    // on Unix-like systems, which is implied by usage of OwnedFd)
// }
