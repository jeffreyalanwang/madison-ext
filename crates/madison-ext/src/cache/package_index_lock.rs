use anyhow::{Context, anyhow};
use futures::{AsyncReadExt, FutureExt};
use futures::future::try_join_all;
use nix::errno::Errno;
use nix::fcntl::{AT_FDCWD, AtFlags};
use nix::libc::O_TMPFILE;
use nix::unistd::linkat;
use uniflight::Merger;
use url::Url;
use std::io::ErrorKind::NotFound;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::io;
use std::sync::{Arc, LazyLock};
use tokio::io::AsyncWriteExt;
use tokio::task::spawn_blocking;
use crate::cache::env;
use crate::http;
use crate::deb822_transform::{self, release::ReleaseFileRef};

/// Link an initialized temp file to a destination.
/// Returns input file if succeeded; if file already existed, returns that file.
async fn open_or_link_tmp_file(target_path: impl AsRef<Path>, tmp_file: tokio::fs::File) -> io::Result<tokio::fs::File> {
    
    let target_path_buf = target_path.as_ref().to_owned();
    let r = spawn_blocking::<_, io::Result<Option<tokio::fs::File>>>(move || {
        match linkat(
            &tmp_file, "",
            AT_FDCWD, &target_path_buf,
            AtFlags::AT_EMPTY_PATH,
        ) {
            Ok(()) => Ok(Some(tmp_file)),
            Err(Errno::EEXIST) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }).await?;

    Ok({
        match r? {
            Some(file) => file,
            None => tokio::fs::File::open(target_path).await?,
        }
    })
}

/// Open file with a new file descriptor.
async fn reopen_by_fd<'source_file>(fd: BorrowedFd<'source_file>) -> io::Result<tokio::fs::File> {
    let path = format!("/proc/self/fd/{}", fd.as_raw_fd());
    tokio::fs::File::open(path).await
}

type SharedResult<T, E> = Result<Arc<T>, Arc<E>>;
fn shared_result<T, E>(result: Result<T, E>) -> SharedResult<T, E> {
    result.map(Arc::new).map_err(Arc::new)
}

static FLIGHTS: LazyLock<
    Merger<
        PathBuf, 
        SharedResult<tokio::fs::File, anyhow::Error>,
    >
> = LazyLock::new(Merger::new);

async fn open_or_init(path: &Path, url: Url) -> anyhow::Result<tokio::fs::File> {
    match tokio::fs::File::open(path).await {
        Err(error) if error.kind() == NotFound => {}, // pass
        Err(error) => return Err(anyhow!(error)),
        Ok(file) => return Ok(file),
    }

    let mut tmp_file = tokio::fs::File::options()
        .read(false)
        .write(true)
        .custom_flags(O_TMPFILE)
        .open( // use our eventual parent dir, as required by Linux O_TMPFILE
            path.parent().context("Provided path should have a parent directory")?
        )
        .await?;

    log::info!("Fetching file contents for destination path {}", path.display());
    let fetch = http::package_index_file::fetch(url).await?;
    let mut processed = deb822_transform::package_index::minify(fetch);
    
    // After minifying the file, it is small enough that we simply read it into memory.
    // This ends up faster than streaming it all the way to disk.
    let mut v = Vec::new();
    processed.read_to_end(&mut v).await?;
    log::info!("Writing temp file for destination path {}", path.display());
    tmp_file.write_all(v.as_slice()).await?;

    log::info!("Moving temp file to destination path {}", path.display());
    let file = open_or_link_tmp_file(path, tmp_file).await?;
    Ok(file)
}

/// Open or initialize a file at a given path, 
/// and return it opened.
/// 
/// If the file does not yet exist, create it, open a write lock,
/// and run an async initialization block on it.
/// 
/// This prevents multiple initializers, and also ensures that
/// readers wait until the initializer completes.
async fn open_or_init_exclusive(path: PathBuf, url: Url) -> anyhow::Result<tokio::fs::File> {
    match FLIGHTS.execute(
        &path, 
        || open_or_init(&path, url).map(shared_result),
    ).await? {
        Ok(opened_file) => {
            Ok(reopen_by_fd(opened_file.as_fd()).await?)
        }
        Err(arc_error) => {
            Err(anyhow!(arc_error))
        }
    }
}

pub type OpenedPackageIndex = (ReleaseFileRef, tokio::fs::File);

/// Filters out any requested files if they have not been cached locally.
#[cfg(feature = "suggest")]
pub(super) async fn open_available_package_index_caches(env: &impl env::PackageIndexTrait, package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> io::Result<Vec<OpenedPackageIndex>> {
    let results = try_join_all(
        package_indexes.into_iter().map(async |file_ref| {
            let path = env.hash_to_path(&file_ref.hash);
            match tokio::spawn(tokio::fs::File::open(path)).await? {
                Ok(file) => Ok(Some( (file_ref, file) )),
                Err(e) if e.kind() == NotFound => Ok(None),
                Err(e) => Err(e),
            }
        })
    ).await?;

    let filtered = results.into_iter().flatten().collect(); // filter out [None]s

    Ok(filtered)
}

/// Opens the corresponding cached file, or fetches it using the available
/// metadata if needed.
/// 
/// Return opened FDs (allowing concurrent delete on Unix-like systems)
pub(super) async fn open_or_fetch_package_index_caches(env: &impl env::PackageIndexListTrait, package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> anyhow::Result<Vec<OpenedPackageIndex>> {
    try_join_all(
        package_indexes.into_iter().map(async |file_ref| {
            let path = env.hash_to_path(&file_ref.hash);
            let file = tokio::spawn(open_or_init_exclusive(
                path, 
                file_ref.url.clone(),
            )).await??;
            Ok((file_ref, file))
        })
    ).await
}

#[cfg(test)]
mod tests {
    use std::iter;
    use tokio::io::AsyncReadExt;
    use crate::cache::env::Env;
    use super::*;

    fn debian_package_index_refs() -> Vec<ReleaseFileRef> {
        const URLS: &[&str] = &[
            "https://deb.debian.org/debian/dists/stable/non-free-firmware/binary-arm64/Packages.xz",
            "https://deb.debian.org/debian/dists/stable/main/binary-arm64/Packages.xz",
        ];

        URLS.iter()
        .enumerate()
        .map(|(i, s)| {
            ReleaseFileRef {
                hash: format!("placeholder_hash_{i}"),
                url: s.parse().unwrap(),
            }
        })
        .collect()
    }

    fn any_release_file_refs() -> Vec<ReleaseFileRef> {
        const FILE_URL: &str = "http://httpbun.com/get";

        iter::from_fn(move || {
            let out = ReleaseFileRef {
                hash: format!("placeholder_hash"),
                url: FILE_URL.parse().unwrap(),
            };
            Some(out)
        })
        .take(600)
        .collect()
    }

    // Note that on WSL under mirrored networking mode,
    /// the ephemeral ports allocated to Linux may be exhausted; this can
    /// be fixed by switching to NAT in WSL settings.
    #[tokio::test]
    #[test_log::test]
    async fn test_open_or_fetch_package_index_caches_matches_metadata() {
        let (env, _guard) = Env::auto_id_test().await;
        let package_indexes = any_release_file_refs();
        
        // Execute
        let opened_files = open_or_fetch_package_index_caches(&env, package_indexes.clone()).await.unwrap();

        // Assert
        assert_eq!(opened_files.len(), package_indexes.len());
        for (expected_metadata, (opened_metadata, mut opened_file)) in package_indexes.into_iter().zip(opened_files) {
            assert_eq!(expected_metadata, opened_metadata);

            let _ = opened_file.read_to_string(&mut String::new()).await.unwrap();
        }
    }

    #[tokio::test]
    #[test_log::test]
    async fn test_open_or_fetch_package_index_caches_populates_file() {
        let (env, _guard) = Env::auto_id_test().await;
        let package_indexes = debian_package_index_refs();
        
        // Execute
        let opened_files = open_or_fetch_package_index_caches(&env, package_indexes.clone()).await.unwrap();

        // Assert
        for (_opened_metadata, mut opened_file) in opened_files {
            let mut file_contents = String::new();
            opened_file.read_to_string(&mut file_contents).await.unwrap();
            log::info!("{file_contents}");
            assert!(file_contents.len() > 0);
        }
    }

}
