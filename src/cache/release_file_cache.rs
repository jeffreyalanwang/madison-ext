use std::error::Error;
use std::io;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::time::SystemTime;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::{io::AsyncReadExt, task::spawn_blocking};
use url::Url;
use crate::ReleaseCacheResult;
use crate::cache::path_rules::{PackageIndexCachePath, PathRules, ReleaseFileCachePath};
use crate::cache::release_file_cache::delete_on_drop::DeleteOnDrop;
use crate::http::etag::CacheUpdate::{NoUpdate, Update};
use crate::http::etag::update_on_etag;
use crate::http::release_file::{ReleaseFetchResult, process_release_file_fetch, try_find_and_fetch_release_file};
use crate::orphans::bytes_try_stream_ext::BytesTryStreamExt as _;
use crate::orphans::try_stream_handler::TryStreamExt as _;
use crate::cache::{MAX_CACHE_AGE, create_file_exclusive, delete_file_and_empty_parents, open_with_read_lock};
use crate::orphans::strip_release_file_basename::strip_release_file_basename;
use crate::transform_deb_822::process_release_file::{ReleaseFileRef, release_file_lines_to_package_index_refs};

/// Contents of a single ReleaseFileCache (for serialization).
#[derive(Serialize, Deserialize)]
struct FileContents {
    etag: Option<String>,
    package_index_files: Vec<ReleaseFileRef>,
}

// All the persisted data that can be read from a ReleaseFileCache file.
struct FileData {
    last_modified: SystemTime,
    etag: Option<String>,
    package_index_files: Vec<ReleaseFileRef>,
}

impl FileData {
    async fn read_last_modified(file: &mut tokio::fs::File) -> io::Result<SystemTime> {
        file.metadata().await?.modified()
    }

    fn from_metadata_and_contents(last_modified: SystemTime, contents: FileContents) -> Self {
        let FileContents { etag, package_index_files } = contents;
        Self {
            last_modified,
            etag,
            package_index_files,
        }
    }

    async fn read_async(file: &mut tokio::fs::File) -> io::Result<Self> {
        Ok(Self::from_metadata_and_contents(
            Self::read_last_modified(file).await?,
            {
                let mut s = String::new();
                file.read_to_string(&mut s).await?;
                serde_json::from_str(&s)?
            },
        ))
    }
}

/// Find the corresponding cache file for the repository
/// at `for_repository` or one of its parent directories,
/// (but not if it is outdated).
/// 
/// Otherwise, initializes one.
/// 
/// # Arguments
/// * `f`: Fetches the data to populate the cache file if it does
///     not currently exist. Returns the URL where it was found +
///     the data itself.
/// 
/// # Returns
/// The cached data, and a guard that, when dropped,
/// closes the cache file's read lock.
pub async fn acquire(cfg: PathRules, for_repository: Url) -> Result<Option<(Vec<ReleaseFileRef>, OwnedFd)>, Box<dyn Error>>
{
    // Try to find an applicable local cache file
    if 
        let Some((
            filepath, // points to `file` for duration of `file`'s lock
            file, // has read lock
            cached_repo_url,
        )) = cfg.try_find_and_open(&for_repository).await?
    {

        // Read + deserialize a snapshot of the cache data
        let FileData {
            last_modified,
            etag,
            package_index_files,
        } = FileData::read_async(&mut file.into()).await?;
        
        // Short-circuit if cache is very recent
        if last_modified.elapsed()? < MAX_CACHE_AGE {
            return Ok(Some((package_index_files, file.into())));
        }

        // Fetch + check etag, begin streaming new data
        match update_on_etag(
            cached_repo_url,
            etag.as_deref(),
        ).await {

            // Short-circuit if fetched etag matches
            Ok(NoUpdate) => return Ok(Some((package_index_files, file.into()))),

            Ok(Update { etag, body }) => {
                let original_path = filepath;
                let file = reopen_with_write_lock(filepath, file)?; // TODO make non-blocking

                process_release_file_fetch(cached_repo_url, etag, body).await
                    .map(|data|
                        (filepath, data)
                    )
            },

            Err(_) => {
                // we need to delete the file and try fetching all, 
                // guessing URLs from scratch.
                let original_path = filepath;
                let file = reopen_with_write_lock(filepath, file)?; // TODO make non-blocking

                try_find_and_fetch_release_file(for_repository).await
                    .map(|data|
                        (cfg.repo_url_to_path(&data.url), data)
                    );
            }
        }

    } else {
        // we need to try fetching all.
        //  check delete old files: no
        //  try_fetch_release_file: yes
        try_find_and_fetch_release_file(for_repository).await
            .map(|data|
                (cfg.repo_url_to_path(data.url), data)
            );
    }

    // If we did not replace the file, delete the file.
    // delete_file_and_empty_parents(&cfg, filepath).await;

    // If we deleted or replaced an old file, delete the difference in package index files.

    // Fetch the new file contents; write them; and return the file.

    Ok(Some(Self { filepath, file }))
}

/// File modifications are always performed by a replace, changing their inode.
/// 
/// If a file is unlinked by delete or replace, it is always done with a write
/// lock active, and package index files not required by new, known-existing
/// cache files are always deleted.
async fn do_update(
    save_to_path: impl AsRef<Path>,
    new_contents: FileContents, 
    old_file: Option<(impl AsRef<Path>, FileId, Vec<ReleaseFileRef>)>,
) {
    // Write the update to a temp file.
    let new_bytes = serde_json::to_vec(&new_contents)?;
    let new_file = spawn_blocking(move || {
        let new_file = std::fs::File::options()
            .write(true)
            .custom_flags(O_TMPFILE)
            .open(&path)?;
        new_file.lock();
        new_file.write_all(new_bytes.as_slice());
        new_file
    }).await??;

    // Take an exclusive lock on the old file if it still exists.
    let old_file = spawn_blocking(|| {
        let file = match std::io::File::open(old_file) {
            Ok(file) if file_ino_id(file) != old_file_id => None,
            Ok(file) => Some(file),
            Err(error) if error.kind() == NOT_FOUND => None,
            Err(error) => return error,
        }?;
        file?.lock();
        file
    }).await??;
    

    let (old_file_path, old_file_id, old_file_data) = old_file.map_or_default(|(a, b, c)| (Some(a), Some(b), Some(c)));

    let (new_file, replaced_file, old_file) = spawn_blocking(|| {

        // Take an exclusive lock + read the replaced file, 
        // but if it is the same inode as the old file, skip
        // so we only take one lock.
        let (replaced_file, replaced_bytes) = match std::io::File::open(save_to_path) {
            Ok(file) if file_ino_id(file) != old_file_id => {
                file.lock();
                let bytes = file.read_to_end()?; // note: crashes if we find a directory
                Some((file, bytes))
            },
            Ok(_) => None,
            Err(error) if error.kind() == NOT_FOUND => None,
            Err(error) => return error,
        };

        Ok((new_file, replaced_file, replaced_bytes, old_file))
    }).await?;

    // Try to write the file. If we are replacing an existing file, either we 
    // own the exclusive lock via `old_file`, or give up and return.

    spawn_blocking(move || -> io::Result<_> {
        let file = create_file_exclusive(&save_to_path, |file| {
            let writer = std::io::BufWriter::new(file);
            serde_json::to_writer(writer, &data);
        })?;
        Ok((save_to_path, file))
    }).await??

}
