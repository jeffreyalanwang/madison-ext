use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io;
use std::io::ErrorKind::NotFound;
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::Duration;
use futures::future::try_join_all;
use nix::{errno::Errno::EEXIST, fcntl::AT_FDCWD, libc::O_TMPFILE};
use nix::{fcntl::AtFlags, unistd::linkat};
use tokio::fs;
use tokio::task::spawn_blocking;

use crate::cache::path_rules::{PackageIndexCachePath, PathRules};
use crate::transform_deb_822::process_release_file::ReleaseFileRef;

mod path_rules;
mod orm;
pub mod release_file_cache;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: Duration = Duration::from_mins(1);

/// Try to open the provided path as a Tokio file with a read lock.
/// 
/// Returns Ok(None) if the file does not exist.
async fn open_with_read_lock(path: &impl AsRef<Path>) -> Result<Option<tokio::fs::File>> {
    spawn_blocking(|| {
        match File::open(path) {
            Ok(file) => {
                file.lock_shared();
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
async fn open_or_init_exclusive(path: impl AsRef<Path>, init: impl AsyncFnOnce(&tokio::fs::File) -> io::Result<()>) -> io::Result<tokio::fs::File> {

    if let Some(file) = open_with_read_lock(&path).await? {
        return Ok(file);
    }

    let tmp_file = match spawn_blocking(|| {
        let file = std::fs::File::options()
            .write(true)
            .custom_flags(O_TMPFILE)
            .open(&path)?;

        file.lock(); // get write lock BEFORE linking to path

        match linkat(
            file.as_fd(), "",
            AT_FDCWD, path.as_ref(),
            AtFlags::AT_EMPTY_PATH,
        ) {
            Ok(_) => Ok(Some(file)),
            Err(error) if error.kind() == AlreadyExists => Ok(None),
            Err(error) => Err(error),
        }
    }).await?? {
        Some(file) => file,

        // If the file is created by someone else first, 
        // skip calling `init`, implicitly drop the tmp_file,
        // and return the file with acquired read lock.
        None => return Ok(open_with_read_lock(&path).await?.unwrap()),
    }.into();

    // Initialize with caller-provided lambda.
    let guard = CallOnDrop(|| { std::fs::remove_file(path) });
    init(&tmp_file).await?;
    guard.forget();

    // Reopen with read-only (shared) lock, and return.
    drop(tmp_file);
    let file = open_with_read_lock(&path).await?.unwrap();
    return Ok(file);
    
}

struct CallOnDrop<F>(F);

impl CallOnDrop {
    fn forget(self) {
        drop(self.0);
        mem::forget(self)
    }
}

impl Drop for CallOnDrop {
    fn drop(self) {
        self.0();
    }
}