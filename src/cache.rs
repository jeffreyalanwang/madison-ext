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

pub mod release_file_cache;
pub mod path_rules;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: Duration = Duration::from_mins(1);

/// Create a file at the requested path, acquiring an exclusive lock
/// before any other processes can get a read lock on the uninitialized file,
/// and call `init` to write initial contents.
/// Then, return the file, opened with a read lock.
/// 
/// If the file is created by someone else first, skip calling `init`
/// and return the file with acquired read lock.
fn create_file_exclusive(path: impl AsRef<Path>, init: impl FnOnce(&std::fs::File)) -> io::Result<std::fs::File> {
    let tmp_file = std::fs::File::options()
        .write(true)
        .custom_flags(O_TMPFILE)
        .open(&path)?;

    if let Err(error) = linkat(
        tmp_file.as_fd(), "",
        AT_FDCWD, path.as_ref(),
        AtFlags::AT_EMPTY_PATH,
    ) {
        return if error == EEXIST {
            drop(tmp_file);
            std::fs::File::open(path)
        } else {
            Err(error.into())
        }
    }

    init(&tmp_file);
    return Ok(tmp_file);
}

pub async fn delete_file_and_empty_parents(cfg: &PathRules, path: impl AsRef<Path>) -> io::Result<()> {
    let canonical_file = path.as_ref().canonicalize();
    let mut path = canonical_file.as_deref().unwrap_or(path.as_ref());

    tokio::fs::remove_file(path).await?;
    
    let Some(top_dir_path) = cfg.into_iter()
        .find(|top_dir_path| path.starts_with(top_dir_path))
        else { return Ok(()) };

    loop {
        path = 
            if let Some(parent) = path.parent() { parent }            
            else { break };

        if !path.starts_with(top_dir_path) || path == top_dir_path { 
            break;
        }

        if let Err(_) = tokio::fs::remove_dir(path).await {
            break;
        };
    }

    Ok(())
}

/// Open, acquire a read lock, and then ensure the file is still
/// linked to the requested path. Retry until this is true or an
/// error occurs.
/// 
/// Only useful if potentially concurrent unlinks of the file
/// occur only after acquiring a write (exclusive) lock on it.
/// 
/// **Returns**: a file that, if the above condition is true, is 
/// linked at `path` and has a read lock.
pub fn open_with_read_lock(path: impl AsRef<Path>) -> io::Result<std::fs::File> {
    Ok(loop {
        let file = std::fs::File::open(&path)?;
        file.lock_shared();
        
        let opened_id = file_ino_id(&file)?;
        let at_path_id = path_ino_id(&path)?;
        
        if opened_id == at_path_id {
            break file;
        }
    })
}

/// Reopen the file at `path` with a write lock, dropping the read-locked
/// guard `file`, and check that the new file is the same file as the old
/// one and still linked at `path`. If the new file does not match or the 
/// path no longer exists, returns `None`.
pub fn reopen_with_write_lock(path: impl AsRef<Path>, file: impl Into<File>) -> io::Result<Option<std::fs::File>> {
    
    let old_file = file.into();
    let file_id = file_ino_id(&old_file)?;
    drop(old_file);

    let new_file = match std::fs::File::open(&path) {
        Ok(file) 
            => file,
        Err(error) if error.kind() == NotFound 
            => return Ok(None),
        Err(error) 
            => return Err(error),
    };

    if file_id != file_ino_id(&new_file)? {
        return Ok(None)
    }

    let at_path_id = match path_ino_id(&path) {
        Ok(id)
            => id,
        Err(error) if error.kind() == NotFound 
            => return Ok(None),
        Err(error)
            => return Err(error),
    };

    if file_id != at_path_id {
        return Ok(None)
    }

    return Ok(Some(new_file))
}

pub fn file_ino_id(new_file: &File) -> io::Result<FileId> {
    let metadata = new_file.metadata()?;
    Ok(FileId(metadata.dev(), metadata.ino()))
}

pub fn path_ino_id(path: impl AsRef<Path>) -> io::Result<FileId> {
    let metadata = std::fs::metadata(path)?;
    Ok(FileId(metadata.dev(), metadata.ino()))
}

#[derive(PartialEq, Eq, Debug)]
struct FileId(u64, u64);

