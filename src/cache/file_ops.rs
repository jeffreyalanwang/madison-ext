use std::io::ErrorKind::AlreadyExists;
use nix::fcntl::AtFlags;
use nix::unistd::linkat;
use nix::libc::O_TMPFILE;
use std::io::ErrorKind::NotFound;
use tokio::task::spawn_blocking;
use std::path::Path;

/// Try to open the provided path as a Tokio file with a read lock.
/// 
/// Returns Ok(None) if the file does not exist.
pub(crate) async fn open_with_read_lock(path: &impl AsRef<Path>) -> io::Result<Option<tokio::fs::File>> {
    spawn_blocking(|| {
        match std::fs::File::open(path) {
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
pub(crate) async fn open_or_init_exclusive(path: impl AsRef<Path>, init: impl AsyncFnOnce(&tokio::fs::File) -> io::Result<()>) -> io::Result<tokio::fs::File> {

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
    trap_drop_future(
        || { std::fs::remove_file(path); },
        || { init(&tmp_file) },
    ).await?;

    // Reopen with read-only (shared) lock, and return.
    drop(tmp_file);
    let file = open_with_read_lock(&path).await?.unwrap();
    return Ok(file);

}

/// Call `f` and return its result. However, if this returned 
/// future is dropped before it is awaited to completion, then
/// call `trap` on drop.
pub(crate) async fn trap_drop_future<R>(trap: impl FnOnce(), f: impl AsyncFnOnce() -> R) -> R {
    struct CallOnDrop<F: FnOnce()>(F);

    impl<F: FnOnce()> CallOnDrop<F> {
        fn forget(self) {
            drop(self.0);
            mem::forget(self)
        }
    }

    impl<F: FnOnce()> Drop for CallOnDrop<F> {
        fn drop(&mut self) {
            self.0()
        }
    }

    let guard = CallOnDrop(trap);
    let r = f().await;
    guard.forget();
    return r;
}
