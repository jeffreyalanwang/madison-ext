use std::ops::Deref;
use crate::cache::MAX_CACHE_AGE;
use sea_orm::prelude::*;
use std::time::SystemTime;

fn now() -> DateTimeUtc {
    DateTimeUtc::from(SystemTime::now())
}

pub trait GetCacheTime {
    fn get_cache_time(&self) -> ChronoUnixTimestamp;
    fn is_too_old(&self) -> bool {
        now() - *self.get_cache_time() < MAX_CACHE_AGE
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

pub mod repository {
    use std::sync::Arc;
    use crate::cache::orm::{now, GetCacheTime, SetCacheTime};
    use sea_orm::entity::prelude::*;
    use sea_orm::{value::ChronoUnixTimestamp, DeriveEntityModel, IntoActiveModel, Set};
    use crate::http::release_file::ReleaseFetchData;
    use crate::http::repository::RepositoryFetchData;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "repository")]
    pub struct Model {
        /// Stores the url of the repository containing the Release file.
        #[sea_orm(primary_key)]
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
                repository_dir: url.parse().map_err(|e| DbErr::TryIntoErr { from: "String", into: "Url", source: Arc::new(e) })?,
                release_files: releases.into_iter().map(Into::into).collect(),
            })
        }
    }
}

/// Stores the top-level Release files.
/// This means those in a suite directory, for a structured repository.
/// In a flat repository, it is located in the repository directory.
pub mod release {
    use std::sync::Arc;
    use crate::cache::orm::{GetCacheTime, SetCacheTime};
    use sea_orm::compound::HasMany;
    use sea_orm::entity::prelude::*;
    use sea_orm::{ColumnAsExpr, FromQueryResult, IntoActiveModel, PartialModelTrait, QuerySelect};
    use macros::partial_model_trait_impl;
    use crate::deb822_transform::release::ReleaseFileRef;
    use crate::http::release_file::ReleaseFetchData;
    use crate::http::repository::RepositoryFetchData;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "release")]
    pub struct Model {
        /// Stores the url of the Release file.
        #[sea_orm(primary_key)]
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
                value.package_index_refs.into_iter().map(Into::into).map(ActiveModel::into_ex)
            );
            active_model_ex
        }
    }

    impl TryFrom<ModelEx> for ReleaseFetchData {
        type Error = DbErr;
        fn try_from(ModelEx { url, package_indexes, .. }: ModelEx) -> Result<Self, Self::Error> {
            Ok(Self {
                url: url.try_into().map_err(|e| DbErr::TryIntoErr { from: "String", into: "Url", source: Arc::new(e) })?,
                package_index_refs: package_indexes.into_iter().map(Into::into).collect(),
            })
        }
    }
}

pub mod package_index_ref {
    use std::default;
    use crate::deb822_transform::release::ReleaseFileRef;
    use sea_orm::entity::prelude::*;
    use sea_orm::{ColumnAsExpr, DeriveEntityModel, FromQueryResult, IntoActiveModel, IntoActiveValue, PartialModelTrait, QuerySelect};
    use std::sync::Arc;
    use macros::partial_model_trait_impl;

    #[sea_orm::model]
    #[derive(Clone, Debug, DeriveEntityModel)]
    #[sea_orm(table_name = "package_index_ref")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub release_url: String,

        pub url: String,

        #[sea_orm(primary_key, indexed)] // also needs its own index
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

    partial_model_trait_impl! {
        ReleaseFileRef {
            hash,
            url => String,
        }
    }
}
