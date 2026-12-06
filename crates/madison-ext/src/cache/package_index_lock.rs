use crate::cache::env;
use crate::cache::package_index_lock::semaphore::OpenedPackageIndexFile;
use crate::deb822_transform::{self, release::ReleaseFileRef};
use crate::http;
use futures::AsyncReadExt;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;
use url::Url;

/// Provides [`open_or_init`].
mod atomic_init {
    use anyhow::anyhow;
    use nix::errno::Errno;
    use nix::fcntl::{AT_FDCWD, AtFlags};
    use nix::libc::O_TMPFILE;
    use nix::unistd::linkat;
    use std::io;
    use std::io::ErrorKind::NotFound;
    use std::path::Path;
    use tokio::task::spawn_blocking;

    /// # Arguments
    /// * final_path: The path that this tmp file will eventually be moved to.
    ///     Used by Linux syscall to determine the filesystem to create the file on.
    async fn create_tmp_file(final_path: impl AsRef<Path>) -> io::Result<tokio::fs::File> {
        let final_path = final_path.as_ref();
        tokio::fs::File::options()
            .read(false)
            .write(true)
            .custom_flags(O_TMPFILE)
            .open( // use our eventual parent dir, as required by Linux O_TMPFILE
                final_path.parent().unwrap_or(final_path),
            )
            .await
    }

    /// Link an initialized temp file to a destination.
    /// Returns input file if succeeded; if file already existed, returns that file.
    async fn open_or_link(target_path: impl AsRef<Path>, tmp_file: tokio::fs::File) -> io::Result<tokio::fs::File> {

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

    pub async fn open_or_init<F>(path: &Path, init: F) -> anyhow::Result<tokio::fs::File>
    where
        F: AsyncFnOnce(&mut tokio::fs::File) -> anyhow::Result<()> + Send,
    {
        match tokio::fs::File::open(path).await {
            Err(error) if error.kind() == NotFound => {}, // pass
            Err(error) => return Err(anyhow!(error)),
            Ok(file) => return Ok(file),
        }

        let mut tmp_file = create_tmp_file(path).await?;

        init(&mut tmp_file).await?;

        log::info!("Moving temp file to destination path {}", path.display());
        let file = open_or_link(path, tmp_file).await?;
        Ok(file)
    }

}

/// Provides uniflight functionality.
mod flights {
    use anyhow::anyhow;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, LazyLock};
    use uniflight::Merger;

    /// Open file with a new file descriptor.
    async fn reopen_by_fd<'source_file>(fd: impl AsRawFd + 'source_file) -> io::Result<tokio::fs::File> {
        let path = format!("/proc/self/fd/{}", fd.as_raw_fd());
        tokio::fs::File::open(path).await
    }

    type DynError = dyn std::error::Error + Send + Sync + 'static;

    /// Makes a normal [`Result`] cloneable.
    #[derive(Debug)]
    enum SharedResult<T, E: ?Sized> {
        Ok(Arc<T>),
        Err(Arc<E>),
    }
    impl<T, E: ?Sized> Clone for SharedResult<T, E> {
        fn clone(&self) -> Self {
            match self {
                Self::Ok(t) => Self::Ok(t.clone()),
                Self::Err(e) => Self::Err(e.clone()),
            }
        }
    }
    impl<T, E> From<Result<T, E>> for SharedResult<T, DynError>
    where
        E: Into<Box<DynError>>,
    {
        fn from(value: Result<T, E>) -> Self {
            match value {
                Ok(t) => Self::Ok(Arc::new(t)),
                Err(e) => Self::Err(e.into().into()),
            }
        }
    }
    impl<T> SharedResult<T, DynError> {
        fn to_anyhow_result(self) -> anyhow::Result<Arc<T>> {
            match self {
                Self::Ok(t) => Ok(t),
                Self::Err(e) => Err(anyhow!(e)),
            }
        }

        /// See [`reopen_by_fd`].
        async fn to_owned_file(self) -> anyhow::Result<tokio::fs::File>
        where
            T: AsRawFd,
        {
            let t = self.to_anyhow_result()?;
            let owned = reopen_by_fd(t).await?;
            Ok(owned)
        }
    }

    static FLIGHTS: LazyLock<
        Merger<
            PathBuf,
            SharedResult<tokio::fs::File, DynError>,
        >
    > = LazyLock::new(Merger::new);

    /// Executes `func` as a uniflight operation, handling cloning
    /// of the result so that all callers receive a unique file
    /// descriptor.
    pub async fn execute_file_init<F, Fut>(key: &Path, func: F) -> anyhow::Result<tokio::fs::File>
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = anyhow::Result<tokio::fs::File>> + Send,
    {
        let f = async || SharedResult::from(func().await);
        let shared_result = FLIGHTS.execute(key, f).await?;
        shared_result.to_owned_file().await
    }
}

/// Prevents the process from exceeding the allowed file descriptor count.
mod semaphore {
    use futures::AsyncRead;
    use futures::future::try_join_all;
    use nix::sys::resource::{Resource, getrlimit};
    use pin_project::{pin_project, pinned_drop};
    use std::cmp::max;
    use std::pin::Pin;
    use std::sync::LazyLock;
    use std::task::{Context, Poll, ready};
    use tokio::sync::{Semaphore, SemaphorePermit};


    static PERMITS_SIZE: LazyLock<usize> = LazyLock::new(|| {
        let (soft, hard) = getrlimit(Resource::RLIMIT_NOFILE).expect("Couldn't get RLIMIT_NOFILE");
        log::info!("Process has soft limit of {soft} open files (note: hard limit is {hard})");

        let total_limit = soft;
        max(total_limit.saturating_sub(256), total_limit / 2).try_into().unwrap_or(usize::MAX)
    });

    static PERMITS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(*PERMITS_SIZE));

    /// Bypass lifetime issues in async callbacks with a newtype
    /// that aliases a permit if its origin semaphore is 'static.
    pub(super) struct StaticSemaphorePermit(SemaphorePermit<'static>);
    impl StaticSemaphorePermit {
        fn take_one(&mut self) -> Option<StaticSemaphorePermit> {
            self.0.split(1).map(StaticSemaphorePermit)
        }
    }

    async fn acquire_many(count: usize) -> StaticSemaphorePermit {
        assert!(
            count <= *PERMITS_SIZE,
            "Need to simultaneously open {} files, but process internal limit is {}",
            count, *PERMITS_SIZE,
        );
        let count = count.try_into().expect("Overflow trying to cast semaphore request count to u32");
        StaticSemaphorePermit(PERMITS.acquire_many(count).await.unwrap())
    }

    #[pin_project(PinnedDrop)]
    pub(crate) struct OpenedPackageIndexFile {
        #[pin]
        pub(super) file: tokio::fs::File,
        pub(super) guard: StaticSemaphorePermit,
    }
    impl AsyncRead for OpenedPackageIndexFile {
        // Copied from `tokio_util`'s implementation of [`tokio_util::compat::Compat`]
        fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, slice: &mut [u8]) -> Poll<std::io::Result<usize>> {
            let mut buf = tokio::io::ReadBuf::new(slice);
            ready!(tokio::io::AsyncRead::poll_read(
            self.project().file,
            cx,
            &mut buf
        ))?;
            Poll::Ready(Ok(buf.filled().len()))
        }
    }
    #[pinned_drop]
    impl PinnedDrop for OpenedPackageIndexFile {
        fn drop(self: Pin<&mut Self>) {
            // Prevent destructuring, as we
            // implicitly drop the guard
        }
    }

    /// Taking a function that maps items of `It` and a semaphore for each one into a future,
    /// join all futures with [`try_join_all`].
    ///
    // Acquires all permits before attempting any of them, preventing a deadlock.
    pub async fn acquire_and_try_join<T, R, E, It, F>(iter: It, map: F) -> Result<Vec<R>, E>
    where
        It: IntoIterator<Item = T>,
        It::IntoIter: ExactSizeIterator,
        F: AsyncFn(T, StaticSemaphorePermit) -> Result<R, E>,
    {
        let iter = iter.into_iter();

        let mut permits = acquire_many(iter.len()).await;
        try_join_all(
            iter.map(|x| {
                let permit = permits.take_one().unwrap();
                map(x, permit)
            })
        ).await
    }
}

async fn fetch_init(url: Url, target_file: &mut tokio::fs::File) -> anyhow::Result<()> {
    let url_dbg = url.to_string();

    log::info!("Fetching file contents from URL {url_dbg}");
    let fetch = http::package_index_file::fetch(url).await?;
    let mut processed = deb822_transform::package_index::minify(fetch);

    // After minifying the file, it is small enough that we simply read it into memory.
    // This ends up faster than streaming it all the way to disk.
    let mut v = Vec::new();
    processed.read_to_end(&mut v).await?;
    log::info!("Writing temp file from URL {url_dbg}");
    target_file.write_all(v.as_slice()).await?;
    Ok(())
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
    let init = async move |file: &mut tokio::fs::File| fetch_init(url, file).await;

    let path_buf = path.clone();
    let open_or_init = async move || atomic_init::open_or_init(&path_buf, init).await;

    Ok(flights::execute_file_init(&path, open_or_init).await?)
}

pub(super) type OpenPackageIndexResult = (ReleaseFileRef, OpenedPackageIndexFile);

/// Opens the corresponding cached file, or fetches it using the available
/// metadata if needed.
/// 
/// Return opened FDs (allowing concurrent delete on Unix-like systems)
pub(super) async fn open_or_fetch_package_index_caches<E, It>(env: &E, package_indexes: It) -> anyhow::Result<Vec<OpenPackageIndexResult>>
where
    E: env::PackageIndexListTrait,
    It: IntoIterator<Item = ReleaseFileRef>,
    It::IntoIter: ExactSizeIterator,
{
    // Call [`Env::hash_to_path`] early to avoid lifetime issues that would
    // arise from moving `env` into the async callback
    let package_indexes = package_indexes.into_iter().map(|metadata| (env.hash_to_path(&metadata.hash), metadata));

    semaphore::acquire_and_try_join(package_indexes, async move |(path, metadata), guard| {
        let file = tokio::spawn(open_or_init_exclusive(
            path,
            metadata.url.clone(),
        )).await??;
        Ok((metadata, OpenedPackageIndexFile { file, guard }))
    }).await
}

/// Filters out any requested files if they have not been cached locally.
#[cfg(feature = "suggest")]
pub(super) async fn open_available_package_index_caches<E, It>(env: &E, package_indexes: It) -> std::io::Result<Vec<OpenPackageIndexResult>>
where
    E: env::PackageIndexListTrait,
    It: IntoIterator<Item = ReleaseFileRef>,
    It::IntoIter: ExactSizeIterator,
{
    use std::io::ErrorKind::NotFound;

    // Call [`Env::hash_to_path`] early to avoid lifetime issues that would
    // arise from moving `env` into the async callback
    let package_indexes = package_indexes.into_iter().map(|metadata| (env.hash_to_path(&metadata.hash), metadata));

    let results = semaphore::acquire_and_try_join(package_indexes, async |(path, metadata), guard| {
        match tokio::spawn(tokio::fs::File::open(path)).await? {
            Ok(file) => Ok(Some(
                (metadata, OpenedPackageIndexFile { file, guard })
            )),
            Err(e) if e.kind() == NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }).await?;

    let filtered = results.into_iter().flatten().collect(); // filter out [None]s

    Ok(filtered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::env::Env;
    use futures::AsyncReadExt;
    use std::iter;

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
                hash: "placeholder_hash".to_string(),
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
        for (expected_metadata, (metadata, mut file)) in package_indexes.into_iter().zip(opened_files) {
            assert_eq!(expected_metadata, metadata);

            let _ = file.read_to_string(&mut String::new()).await.unwrap();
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
        for (_, mut file) in opened_files {
            let mut file_contents = String::new();
            file.read_to_string(&mut file_contents).await.unwrap();
            log::info!("{file_contents}");
            assert!(file_contents.len() > 0);
        }
    }

}
