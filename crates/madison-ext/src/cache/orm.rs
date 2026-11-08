use crate::cache::path_rules::RELEASE_CACHE_DB;
use sea_orm::{ConnectOptions, Database, DatabaseConnection, sqlx::sqlite::SqliteJournalMode};
use tokio::sync::OnceCell;

pub async fn get_db_connection() -> &'static DatabaseConnection {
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
    }).await
}

pub mod repo_index {
    use crate::cache::MAX_CACHE_AGE;
    use sea_orm::entity::prelude::*;
    use sea_orm::{DeriveEntityModel, value::ChronoUnixTimestamp};
    use std::time::SystemTime;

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

    impl Model {
        pub fn is_too_old(&self) -> bool {
            DateTimeUtc::from(SystemTime::now()) - self.last_modified.to_utc() > MAX_CACHE_AGE
        }
    }
    impl ActiveModelEx {
        pub fn update_last_modified_time(self) -> Self {
            self.set_last_modified(DateTimeUtc::from(SystemTime::now()))
        }
    }

}

pub mod package_index_ref {
    use crate::transform_deb_822::process_release_file::ReleaseFileRef;
    use sea_orm::entity::prelude::*;
    use sea_orm::{DeriveEntityModel, FromQueryResult, IntoActiveModel, PartialModelTrait, QuerySelect};
    use std::sync::Arc;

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

    #[derive(Debug, DerivePartialModel)]
    #[sea_orm(entity = "Entity", into_active_model)]
    struct _ReleaseFileRef { hash: String, url: String }
    impl From<ReleaseFileRef> for _ReleaseFileRef {
        fn from(ReleaseFileRef { hash, url }: ReleaseFileRef) -> Self {
            Self { hash, url: url.into() }
        }
    }
    impl TryFrom<_ReleaseFileRef> for ReleaseFileRef {
        type Error = DbErr;
        fn try_from(_ReleaseFileRef { hash, url }: _ReleaseFileRef) -> Result<Self, Self::Error> {
            let url = url
                .parse()
                .map_err(|error| DbErr::TryIntoErr {
                    from: "String",
                    into: "Url", 
                    source: Arc::new(error),
                })?;
            Ok(Self { hash, url })
        }
    }

    impl FromQueryResult for ReleaseFileRef {
        fn from_query_result(res: &QueryResult, pre: &str) -> Result<Self, DbErr> {
            _ReleaseFileRef::from_query_result(res, pre).and_then(TryInto::try_into)
        }
    }
    impl PartialModelTrait for ReleaseFileRef {
        fn select_cols_nested<S: QuerySelect>(
            select: S,
            prefix: Option<&str>,
            alias: Option<&'static str>,
        ) -> S {
            _ReleaseFileRef::select_cols_nested(select, prefix, alias)
        }
    } 
    impl IntoActiveModel<ActiveModel> for ReleaseFileRef {
        fn into_active_model(self) -> ActiveModel {
            let serialized: _ReleaseFileRef = self.into();
            serialized.into_active_model()
        }
    }

}
