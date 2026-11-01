use futures::TryStreamExt;
use tokio_stream::wrappers::ReadDirStream;
use std::{env, io, path::Path};
use std::path::PathBuf;

static CACHE_DIR: &Path = env::var("CACHE_DIR").as_deref()
    .unwrap_or("/var/cache/madison-ext/")
    .as_ref();

static PACKAGE_INDEX_CACHE_DIR: PathBuf = CACHE_DIR.join("pool/");

pub fn get_release_cache_location() -> impl AsRef<Path> {
    let out = CACHE_DIR.join("release_cache.sqlite");
    println!("Reading from cache database at {}", out);
    out
}

/// The filepath at which to cache a package index (Packages, Sources).
pub fn hash_to_path(hash: &str) -> impl AsRef<Path> {
    PACKAGE_INDEX_CACHE_DIR.join(hash)
}

/// Hash of all package indexes with available cache.
pub async fn all_cached_hashes() -> io::Result<Vec<String>> {
    let stream: ReadDirStream = tokio::fs::read_dir(PACKAGE_INDEX_CACHE_DIR)
        .await?
        .into();

    stream
        .and_then(|dir_entry| dir_entry.file_name().into_string())
        .try_collect()
}
