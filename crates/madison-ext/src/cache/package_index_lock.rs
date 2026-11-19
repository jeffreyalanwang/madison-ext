use anyhow::Context;
use futures::future::try_join_all;
use nix::errno::Errno;
use nix::fcntl::{AT_FDCWD, AtFlags};
use nix::libc::O_TMPFILE;
use nix::unistd::linkat;
use std::io::ErrorKind::NotFound;
use std::os::fd::AsFd as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;
use std::{io, mem};
use tokio::io::copy_buf;
use tokio::task::spawn_blocking;
use tokio_util::compat::FuturesAsyncReadCompatExt as _;
use crate::cache::env;
use crate::http;
use crate::deb822_transform::package_index::process_package_index;
use crate::deb822_transform::release::ReleaseFileRef;

/// Try to open the provided path as a Tokio file with a read lock.
/// 
/// Returns Ok(None) if the file does not exist.
async fn open_with_read_lock(path: &impl AsRef<Path>) -> io::Result<Option<tokio::fs::File>> {
    let path = path.as_ref().to_owned();
    spawn_blocking(move || {
        match std::fs::File::open(path) {
            Ok(file) => {
                file.lock_shared()?;
                Ok(Some(file.into()))
            }
            Err(error) if error.kind() == NotFound => {
                Ok(None)
            } 
            Err(error) => {
                Err(error)
            }
        }
    }).await?
}

/// Call `f` and return its result. However, if this returned 
/// future is dropped before it is awaited to completion, then
/// call `trap` on drop.
async fn trap_drop_future<R>(trap: impl FnOnce(), f: impl AsyncFnOnce() -> R) -> R {
    struct CallOnDrop<F: FnOnce()>(Option<F>);

    impl<F: FnOnce()> CallOnDrop<F> {
        fn forget(mut self) {
            self.0 = None;
            mem::forget(self)
        }
    }

    impl<F: FnOnce()> Drop for CallOnDrop<F> {
        fn drop(&mut self) {
            if let Some(f) = self.0.take() {
                f()
            }
        }
    }

    let guard = CallOnDrop(Some(trap));
    let r = f().await;
    guard.forget();
    r
}

/// Open or initialize a file at a given path, 
/// and return it opened with a read lock.
/// 
/// If the file does not yet exist, create it, open a write lock,
/// and run an async initialization block on it. Downgrades to
/// a read lock (by reopening) and then returns a handle to the 
/// file.
/// 
/// This prevents multiple initializers, and also ensures that
/// readers wait until the initializer completes.
async fn open_or_init_exclusive(path: impl AsRef<Path>, init: impl AsyncFnOnce(&mut tokio::fs::File) -> anyhow::Result<()>) -> anyhow::Result<tokio::fs::File> {
    let path = path.as_ref();
    
    if let Some(file) = open_with_read_lock(&path).await? {
        log::info!("File already initialized at {}", path.display());
        return Ok(file);
    }

    let path_buf = path.to_owned();     // [PathBuf] so that we can move into the [spawn_blocking] instead of causing lifetime issues
    let mut tmp_file: tokio::fs::File = match spawn_blocking::<_, anyhow::Result<_>>(move || {
        let file = std::fs::File::options()
            .write(true)
            .custom_flags(O_TMPFILE)
            .open( // use our eventual parent dir, as required by Linux O_TMPFILE
                path_buf.parent().context("Provided path should have a parent directory")?
            )?;

        file.lock()?; // get write lock BEFORE linking to path

        match linkat(
            file.as_fd(), "",
            AT_FDCWD, &path_buf,
            AtFlags::AT_EMPTY_PATH,
        ) {
            Ok(_) => Ok(Some(file)),
            Err(Errno::EEXIST) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }).await?? {
        Some(file) => file,

        // If the file is created by someone else first, 
        // skip calling `init`, implicitly drop the tmp_file,
        // and return the file with acquired read lock.
        None => return Ok(open_with_read_lock(&path).await?.unwrap()),
    }.into();

    // Initialize with caller-provided lambda.
    log::info!("Initializing file at destination path {}", path.display());
    trap_drop_future(
        || { let _ = std::fs::remove_file(path); },
        || { 
            init(&mut tmp_file) 
        },
    ).await?;
    log::debug!("Initialized file at destination path {}", path.display());

    // Reopen with read-only (shared) lock, and return.
    drop(tmp_file);
    let file = open_with_read_lock(&path).await?.unwrap();
    Ok(file)

}

pub type OpenedPackageIndex = (ReleaseFileRef, tokio::fs::File);

/// Filters out any requested files if they have not been cached locally.
#[cfg(feature = "suggest")]
pub(super) async fn open_available_package_index_caches(env: &impl env::PackageIndexTrait, package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> io::Result<Vec<OpenedPackageIndex>> {
    let results = try_join_all(
        package_indexes.into_iter().map(async |file_ref| {
            let path = env.hash_to_path(&file_ref.hash);
            match open_with_read_lock(&path).await {
                Ok(Some(file)) => Ok(Some( (file_ref, file) )),
                Ok(None) => Ok(None),
                Err(e) => Err(e),
            }
        })
    ).await?;

    let filtered = results.into_iter().flatten().collect(); // filter out [None]s

    Ok(filtered)
}

/// Open the corresponding cached file, or fetches it using the available
/// metadata if needed.
/// 
/// Return opened FDs (allowing concurrent delete on Unix-like systems)
pub(super) async fn open_or_fetch_package_index_caches(env: &impl env::PackageIndexListTrait, package_indexes: impl IntoIterator<Item = ReleaseFileRef>) -> anyhow::Result<Vec<OpenedPackageIndex>> {
    try_join_all(
        package_indexes.into_iter().map(async |file_ref| {
            let path = env.hash_to_path(&file_ref.hash);
            open_or_init_exclusive(path, async |file| {
                let fetch = http::package_index_file::fetch(file_ref.url.clone()).await?;                
                let mut processed = process_package_index(fetch).compat();
                copy_buf(&mut processed, file).await?;
                Ok(())
            }).await.map(|file| (file_ref, file))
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

        let mut i = 0;
        iter::from_fn(move || {
            let out = ReleaseFileRef {
                hash: format!("placeholder_hash_{i}"),
                url: FILE_URL.parse().unwrap(),
            };
            i += 1;
            Some(out)
        })
        .take(1500)
        .collect()
    }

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

    #[tokio::test]
    #[test_log::test]
    async fn temp() {
        
        let (env, _guard) = Env::auto_id_test().await;
        let package_indexes = asdf::release_file_refs();
        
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
