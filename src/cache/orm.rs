use sea_orm::{ConnectOptions, Database, DatabaseConnection, sqlx::sqlite::SqliteJournalMode};
use tokio::sync::OnceCell;
use crate::cache::path_rules::RELEASE_CACHE_DB;

pub async fn get_db_connection() -> DatabaseConnection {
    static DB: OnceCell<DatabaseConnection> = OnceCell::const_new();

    DB.get_or_init(async || {
        let connection_url = format!(
            "sqlite://{}?mode=rwc", 
            RELEASE_CACHE_DB.to_str().unwrap(),
        );

        let mut opts = ConnectOptions::new(connection_url);

        opts.map_sqlx_sqlite_opts(|sqlite_opts| sqlite_opts
            .journal_mode(SqliteJournalMode::Memory) // just caching purposes
        );

        Database::connect(opts).await.unwrap()
    }).await.clone()
}

pub mod repo_index {
    use sea_orm::{DeriveEntityModel, value::ChronoUnixTimestamp};
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "repo_index")]
    pub struct Model {
    
        /// Stores the url of the repository containing the Release file.
        #[sea_orm(primary_key)]
        pub url: String,

        /// The last time this record in local cache was synced.
        pub last_modified: ChronoUnixTimestamp,

        /// Stores an ETag value (via the etag header if available; 
        /// otherwise, the server's last-modified header; otherwise,
        /// Option::None.)
        pub etag: Option<String>,

        // Relations

        #[sea_orm(has_many)]
        pub package_indexes: HasMany<super::package_index_ref::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

}

pub mod package_index_ref {
    use sea_orm::DeriveEntityModel;
    use sea_orm::entity::prelude::*;

use crate::transform_deb_822::process_release_file::ReleaseFileRef;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "package_index_ref")]
    pub struct Model {

        #[sea_orm(primary_key)]
        pub repo_url: String,
    
        pub url: String,
    
        #[sea_orm(primary_key, indexed)] // also needs its own index
        pub hash: String,

        // Relations
    
        #[sea_orm(
            belongs_to, 
            from = "repo_url", 
            to = "url", 
            on_update = "Cascade",
            on_delete = "Cascade",
        )]
        pub repo: BelongsTo<super::repo_index::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    impl From<ReleaseFileRef> for ActiveModelEx {
        fn from(ReleaseFileRef { hash, url }: ReleaseFileRef) -> Self {
            ActiveModel::builder()
                .set_hash(hash)
                .set_url(url)
        }
    }

}
