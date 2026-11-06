use sea_orm::{ConnectOptions, Database, DatabaseConnection, sqlx::sqlite::SqliteJournalMode};
use tokio::sync::OnceCell;
use crate::cache::path_rules::RELEASE_CACHE_DB;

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
    use std::str::FromStr;
use std::sync::Arc;

use sea_orm::sqlx::Row;
use sea_orm::{DeriveEntityModel, FromQueryResult, Iterable as _, PartialModelTrait, QuerySelect};
    use sea_orm::entity::prelude::*;
use struct_to_enum::FieldNames;
use strum::VariantNames;

use crate::transform_deb_822::process_release_file::{ReleaseFileRef, ReleaseFileRefFieldName};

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

    impl FromQueryResult for ReleaseFileRef {
        fn from_query_result(res: &QueryResult, pre: &str) -> Result<Self, DbErr> {
            let row = res
                .try_as_sqlite_row()
                .ok_or_else(|| DbErr::Custom("Expected SQLite row".to_owned()))?;

            let hash = row
                .try_get::<String, &str>(format!("{pre}Hash").as_ref())
                .map_err(Arc::new)
                .map_err(RuntimeErr::SqlxError)
                .map_err(DbErr::Exec)?;
            let url = row
                .try_get::<String, &str>(format!("{pre}Url").as_ref())
                .map_err(Arc::new)
                .map_err(RuntimeErr::SqlxError)
                .map_err(DbErr::Exec)?
                .parse()
                .map_err(Arc::new)
                .map_err(|source| DbErr::TryIntoErr { from: "string", into: "Url", source })?;

            Ok(Self { hash, url })
        }
    }

    impl PartialModelTrait for ReleaseFileRef {
        fn select_cols_nested<S: QuerySelect>(
            select: S,
            prefix: Option<&str>,
            alias: Option<&'static str>,
        ) -> S {
            ReleaseFileRef::field_names()
            .iter()
            .map(|field| {
                let field_name: &'static str = field.into();
                let col = Column::iter().find(|col| col.as_str() == field_name).unwrap();
                (field_name, col)
            })
            .fold(select, |select, (col_name, col)| {
                if prefix.is_none() && alias.is_none() {
                    select.column(col)
                } else {
                    let select_as = format!("{}{col_name}", prefix.unwrap_or_default());
                    if let Some(alias) = alias {
                        select.column_as(Expr::col((alias, col)), select_as)
                    } else {
                        select.column_as(col, select_as)
                    }
                }
            })
        }
    } 

}
