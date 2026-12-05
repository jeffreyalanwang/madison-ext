use anyhow::Context;
use futures::TryStreamExt;
use log::LevelFilter;
use sea_orm::{DatabaseConnection, DatabaseTransaction, DbErr, TransactionTrait};
use std::future;
use std::io;
use std::io::ErrorKind::AlreadyExists;
use std::path::{Path, PathBuf};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReadDirStream;

pub struct Env {
    release_cache_db: DatabaseConnection,
    package_index_cache_dir: PathBuf,
}

impl AsRef<Env> for Env {
    fn as_ref(&self) -> &Env {
        self
    }
}

impl Env {
    /// Creates an instance and ensures all directories and files' existence.
    /// 
    /// # Errors
    /// If database or directories could not be opened.
    pub async fn init(parent_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        ensure_dir_all(parent_dir.as_ref()).await.context("Couldn't create cache directory")?;
        Ok(Self {
            release_cache_db: connect_db(parent_dir.as_ref()).await?,
            package_index_cache_dir: ensure_package_index_cache_dir(parent_dir.as_ref()).await?,
        })
    }
}

#[cfg(feature = "test-util")]
pub mod test_util {
    use short_id::short_id_with_bytes;
    use super::Env;
    use std::path::PathBuf;

    impl Env {
        pub async fn test(test_id: &str) -> (Self, CacheGuard) {
            let dir = format!("/tmp/madison-ext-test-envs/{}/", test_id).into();
            let _ = tokio::fs::remove_dir_all(&dir); // if no dir existed, still OK

            let this = Self::init(&dir).await.unwrap();

            (this, CacheGuard(dir))
        }

        pub async fn auto_id_test() -> (Self, CacheGuard) {
            let test_id = test_id();
            log::info!("Generated test ID: {test_id}");
            Self::test(&test_id).await
        }
    }

    pub struct CacheGuard(PathBuf);
    impl Drop for CacheGuard {
        fn drop(&mut self) {
            // Perform an atomic recursive delete of the directory.
            let CacheGuard(path) = self;
            let tmp_path = path.with_file_name({
                let mut file_name = path.file_name().unwrap().to_owned();
                file_name.push(".delete");
                file_name
            });
            if let Err(error) = std::fs::rename(&path, &tmp_path) {
                log::error!(
                    "Failed to rename dir pre-deletion from {} to {}: {error:?}",
                    path.display(), tmp_path.display(),
                );
            }

            if let Err(error) = std::fs::remove_dir_all(&tmp_path) {
                log::error!(
                    "Failed to remove dir {}: {error:?}",
                    tmp_path.display(),
                );
            }

            log::info!(
                "Removed temp test dir at {}",
                path.display(),
            );
        }
    }

    fn test_id() -> String {
        let a = chrono::Local::now().to_rfc3339();
        let b = short_id_with_bytes(6).unwrap();
        format!("{a}_{b}")
    }
}

async fn ensure_package_index_cache_dir(parent_dir: &Path) -> io::Result<PathBuf> {
    let out = parent_dir.join("pool/");
    ensure_dir_all(&out).await?;
    Ok(out)
}

async fn ensure_dir_all(dir_path: impl AsRef<Path>) -> io::Result<()> {
    match tokio::fs::create_dir_all(dir_path).await {
        Err(error) if error.kind() == AlreadyExists => Ok(()),
        x => x,
    }
}

async fn connect_db(parent_dir: &Path) -> Result<DatabaseConnection, DbErr> {
    use sea_orm::{ConnectOptions, Database, sqlx::sqlite::SqliteJournalMode};

    let connection_url = format!(
        "sqlite://{}/release_cache.sqlite?mode=rwc",
        parent_dir.to_string_lossy().trim_end_matches('/'),
    );

    let mut opts = ConnectOptions::new(connection_url);
    opts
        .map_sqlx_sqlite_opts(|sqlite_opts| sqlite_opts
            .journal_mode(SqliteJournalMode::Memory) // just caching purposes
        )
        .sqlx_logging_level(LevelFilter::Trace);

    let db = Database::connect(opts).await?;

    // initialize schema
    let crate_name = module_path!().split("::").next().unwrap();
    db.get_schema_registry(crate_name).sync(&db).await?;

    Ok(db)
}

pub trait DbTrait {
    fn db(&self) -> DatabaseConnection;
    async fn txn(&self) -> Result<DatabaseTransaction, DbErr> {
        self.db().begin().await
    }
}

impl<T> DbTrait for T
where
    T: AsRef<Env>,
{
    fn db(&self) -> DatabaseConnection {
        self.as_ref().release_cache_db.clone()
    }
}

pub trait PackageIndexTrait {
    /// The filepath at which to cache a package index (Packages, Sources).
    fn hash_to_path(&self, hash: &str) -> PathBuf;
}

impl<T> PackageIndexTrait for T
where
    T: AsRef<Env>,
{
    fn hash_to_path(&self, hash: &str) -> PathBuf {
        self.as_ref().package_index_cache_dir.join(hash)
    }
}

pub trait PackageIndexListTrait: PackageIndexTrait {
    /// Hash of all package indexes available in cache.
    async fn all_cached_hashes(&self) -> io::Result<Vec<String>>;
}

impl<T> PackageIndexListTrait for T
where
    T: AsRef<Env>,
{
    async fn all_cached_hashes(&self) -> io::Result<Vec<String>> {
        let read_dir = tokio::fs::read_dir(&self.as_ref().package_index_cache_dir).await?;
        let stream = ReadDirStream::new(read_dir);

        stream
        .and_then(|dir_entry| future::ready(
            dir_entry.file_name().into_string()
            .map_err(|file_name| io::Error::other(format!("Could not convert into string: {}", file_name.to_string_lossy())))
        ))
        .collect()
        .await
    }
}
