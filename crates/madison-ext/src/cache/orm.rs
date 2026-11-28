use crate::cache::MAX_CACHE_AGE;
use sea_orm::prelude::*;
use std::sync::Arc;
use std::time::SystemTime;
use url::Url;

fn now() -> DateTimeUtc {
    DateTimeUtc::from(SystemTime::now())
}

pub trait GetCacheTime {
    fn get_cache_time(&self) -> ChronoUnixTimestamp;
    fn is_too_old(&self) -> bool {
        let now = now();
        let cache_time = *self.get_cache_time();
        now - cache_time > MAX_CACHE_AGE
    }
}

pub trait SetCacheTime {
    fn set_cache_time(self, cache_time: ChronoUnixTimestamp) -> Self;
    fn update_last_modified_time(self) -> Self
    where
        Self: Sized,
    {
        self.set_cache_time(now().into())
    }
}

/// Parse the string into a URL
#[allow(clippy::needless_pass_by_value)]
fn parse_db_string_to_url(db_string: String) -> Result<Url, DbErr> {
    db_string.parse().map_err(|err| {
        DbErr::TryIntoErr {
            from: "String",
            into: "Url",
            source: Arc::new(err),
        }
    })
}

macro_rules! impl_partial_model_trait {
    (
        $target:ty {
            $( $col:expr ),* $(,)?
        }
    ) => {
        impl PartialModelTrait for $target {
            fn select_cols_nested<S: sea_orm::QuerySelect>(select: S, pre: Option<&str>, nested_alias: Option<&'static str>) -> S {
                $(
                    let select = {
                        let col_alias = format!("{}{}", pre.unwrap_or_default(), $col.as_str());
                        let col_expr = match nested_alias {
                            None => sea_orm::ColumnAsExpr::into_column_as_expr($col),
                            Some(nested_alias) => {
                                let expr = Expr::col((nested_alias, $col));
                                $col.select_as(expr)
                            }
                        };
                        select.column_as(col_expr, col_alias)
                    };
                )*
                select
            }
        }
    };
}

pub mod repository {
    use crate::cache::orm::{GetCacheTime, SetCacheTime, parse_db_string_to_url};
    use crate::http::repository::RepositoryFetchData;
    use sea_orm::entity::prelude::*;
    use sea_orm::{DeriveEntityModel, value::ChronoUnixTimestamp};

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "repository")]
    pub struct Model {
        /// Stores the url of the repository containing the Release file.
        #[sea_orm(primary_key, auto_increment = false)]
        pub url: String,

        /// The last time this record in local cache was synced.
        pub last_modified: ChronoUnixTimestamp,

        // Relations
        #[sea_orm(has_many)]
        pub releases: HasMany<super::release::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    impl GetCacheTime for ModelEx {
        fn get_cache_time(&self) -> ChronoUnixTimestamp {
            self.last_modified
        }
    }
    impl SetCacheTime for ActiveModelEx {
        fn set_cache_time(self, cache_time: ChronoUnixTimestamp) -> Self {
            self.set_last_modified(cache_time)
        }
    }

    impl From<RepositoryFetchData> for ActiveModelEx {
        fn from(RepositoryFetchData { repository_dir, release_files }: RepositoryFetchData) -> Self {
            let mut active_model_ex = ActiveModel::builder()
                .set_url(repository_dir);
            active_model_ex.releases.replace_all(
                release_files.into_iter().map(Into::into)
            );
            active_model_ex
        }
    }
    impl TryFrom<ModelEx> for RepositoryFetchData {
        type Error = DbErr;
        fn try_from(ModelEx { url, releases, .. }: ModelEx) -> Result<Self, Self::Error> {
            Ok(Self {
                repository_dir: parse_db_string_to_url(url)?,
                release_files: releases.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            })
        }
    }
}

/// Stores the top-level Release files.
/// This means those in a suite directory, for a structured repository.
/// In a flat repository, it is located in the repository directory.
pub mod release {
    use crate::cache::orm::parse_db_string_to_url;
    use crate::http::release_file::ReleaseFetchData;
    use sea_orm::compound::HasMany;
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "release")]
    pub struct Model {
        /// Stores the url of the Release file.
        #[sea_orm(primary_key, auto_increment = false)]
        pub url: String,

        pub repository_url: String,

        // Relations
        #[sea_orm(
            belongs_to,
            from = "repository_url",
            to = "url",
            on_update = "Cascade",
            on_delete = "Cascade"
        )]
        pub repository: BelongsTo<super::repository::Entity>,

        #[sea_orm(has_many)]
        pub package_indexes: HasMany<super::package_index_ref::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    impl From<ReleaseFetchData> for ActiveModelEx {
        fn from(value: ReleaseFetchData) -> Self {
            let mut active_model_ex = ActiveModel::builder()
                .set_url(value.url);
            active_model_ex.package_indexes.replace_all(
                value.package_index_refs.into_iter().map(Into::into)
            );
            active_model_ex
        }
    }
    impl TryFrom<ModelEx> for ReleaseFetchData {
        type Error = DbErr;
        fn try_from(ModelEx { url, package_indexes, .. }: ModelEx) -> Result<Self, Self::Error> {
            Ok(Self {
                url: parse_db_string_to_url(url)?,
                package_index_refs: package_indexes.into_iter().map(TryFrom::try_from).collect::<Result<_, _>>()?,
            })
        }
    }
}

pub mod package_index_ref {
    use crate::cache::orm::parse_db_string_to_url;
    use crate::deb822_transform::release::ReleaseFileRef;
    use sea_orm::entity::prelude::*;
    use sea_orm::{DeriveEntityModel, FromQueryResult, PartialModelTrait};

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "package_index_ref")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub url: String,

        pub release_url: String,

        #[sea_orm(indexed)]
        pub hash: String,

        // Relations
        #[sea_orm(
            belongs_to,
            from = "release_url",
            to = "url",
            on_update = "Cascade",
            on_delete = "Cascade"
        )]
        pub release: BelongsTo<super::release::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    impl From<ReleaseFileRef> for ActiveModelEx {
        fn from(ReleaseFileRef { hash, url }: ReleaseFileRef) -> Self {
            ActiveModelEx::new()
                .set_hash(hash)
                .set_url(url)
        }
    }
    impl TryFrom<ModelEx> for ReleaseFileRef {
        type Error = DbErr;
        fn try_from(from: ModelEx) -> Result<Self, Self::Error> {
            let Model { url, hash, .. } = from.into();
            Ok(Self {
                url: parse_db_string_to_url(url)?,
                hash,
            })
        }
    }

    impl FromQueryResult for ReleaseFileRef {
        fn from_query_result(row: &QueryResult, pre: &str) -> Result<Self, DbErr> {
            Ok(Self {
                hash: row.try_get_nullable(pre, Column::Hash.as_str())?,
                url: {
                    let s = row.try_get_nullable(pre, Column::Hash.as_str())?;
                    parse_db_string_to_url(s)?
                },
            })
        }
    }
    impl_partial_model_trait!{
        ReleaseFileRef {
            Column::Hash,
            Column::Url,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::cache::orm::{self, SetCacheTime};
    use crate::http::repository::RepositoryFetchData;
    use crate::http::release_file::ReleaseFetchData;
    use crate::deb822_transform::release::ReleaseFileRef;
    use crate::cache::env::{Env, DbTrait};

    #[tokio::test]
    #[test_log::test]
    async fn test_insert_repository_in_empty_db() {
        let test_id = chrono::Local::now().to_rfc3339();
        let (run_env, _cache_guard) = Env::test(&test_id).await;
        let db = run_env.db();

        let repository_to_insert = RepositoryFetchData {
            repository_dir: "https://deb.debian.org/debian/dists/".parse().unwrap(),
            release_files: vec![
                ReleaseFetchData {
                    url: "https://deb.debian.org/debian/dists/trixie/InRelease".parse().unwrap(),
                    package_index_refs: vec![
                        ReleaseFileRef { 
                            hash: "effca44697175f0774bf6fba168143c4".to_string(), 
                            url: "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/Packages.xz".parse().unwrap(),
                        },
                    ], 
                },
            ],
        };

        // Execute
        orm::repository::ActiveModelEx::from(repository_to_insert)
            .update_last_modified_time()
            .insert(&db)
            .await.unwrap();        
    }
}