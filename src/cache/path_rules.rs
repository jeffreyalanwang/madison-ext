use futures::TryStreamExt;
use tokio_stream::wrappers::ReadDirStream;
use std::future;
use std::sync::LazyLock;
use std::{env, io, path::Path};
use std::path::PathBuf;

static CACHE_DIR: LazyLock<PathBuf> = LazyLock::new(|| 
    env::var("CACHE_DIR").as_deref()
    .unwrap_or("/var/cache/madison-ext/")
    .to_owned()
    .into()
);

pub static PACKAGE_INDEX_CACHE_DIR: LazyLock<PathBuf> = LazyLock::new(|| 
    CACHE_DIR.join("pool/")
);

pub static RELEASE_CACHE_DB: LazyLock<PathBuf> = LazyLock::new(||
    CACHE_DIR.join("release_cache.sqlite")
);

/// The filepath at which to cache a package index (Packages, Sources).
pub fn hash_to_path(hash: &str) -> impl AsRef<Path> {
    PACKAGE_INDEX_CACHE_DIR.join(hash)
}

/// Hash of all package indexes with available cache.
pub async fn all_cached_hashes() -> io::Result<Vec<String>> {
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
