use futures::TryStreamExt;
use std::future;
use std::io;
use std::path::PathBuf;
use std::sync::{LazyLock, OnceLock};
use tokio_stream::wrappers::ReadDirStream;

static CACHE_DIR: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn init_dir_var(value: PathBuf) {
    CACHE_DIR.set(value).expect("Should only set env variables once");
}

static PACKAGE_INDEX_CACHE_DIR: LazyLock<PathBuf> = LazyLock::new(||
    CACHE_DIR.get().unwrap().join("pool/")
);

pub(super) static RELEASE_CACHE_DB: LazyLock<PathBuf> = LazyLock::new(||
    CACHE_DIR.get().unwrap().join("release_cache.sqlite")
);

/// The filepath at which to cache a package index (Packages, Sources).
pub(super) fn hash_to_path(hash: &str) -> PathBuf {
    PACKAGE_INDEX_CACHE_DIR.join(hash)
}

/// Hash of all package indexes with available cache.
pub(super) async fn all_cached_hashes() -> io::Result<Vec<String>> {
    let read_dir = tokio::fs::read_dir(&*PACKAGE_INDEX_CACHE_DIR)
        .await?;

    let stream = ReadDirStream::new(read_dir);

    stream
        .and_then(|dir_entry| future::ready(
            dir_entry.file_name().into_string()
            .map_err(|_| io::Error::other("Could not convert filename into string"))
        ))
        .try_collect()
        .await
}
