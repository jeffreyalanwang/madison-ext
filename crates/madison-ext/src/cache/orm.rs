use crate::cache::MAX_CACHE_AGE;
use sea_orm::prelude::{ChronoUnixTimestamp, DateTimeUtc};
use std::time::SystemTime;

pub trait GetCacheTime {
    fn get_cache_time(&self) -> ChronoUnixTimestamp;
    fn is_too_old(&self) -> bool {
        DateTimeUtc::from(SystemTime::now()) - self.get_cache_time().to_utc() > MAX_CACHE_AGE
    }
}

pub trait SetCacheTime {
    fn set_cache_time(self, cache_time: ChronoUnixTimestamp) -> Self;
    fn update_last_modified_time(self) -> Self
    where
        Self: Sized,
    {
        self.set_cache_time(DateTimeUtc::from(SystemTime::now()).into())
    }
}

pub mod repository {
    use crate::cache::orm::{GetCacheTime, SetCacheTime};
    use sea_orm::entity::prelude::*;
    use sea_orm::{value::ChronoUnixTimestamp, DeriveEntityModel, IntoActiveModel, Set};
    use crate::http::repository::Repository;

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

    impl GetCacheTime for Model {
        fn get_cache_time(&self) -> ChronoUnixTimestamp {
            self.last_modified
        }
    }

    impl SetCacheTime for ActiveModel {
        fn set_cache_time(mut self, cache_time: ChronoUnixTimestamp) -> Self {
            self.last_modified = Set(cache_time);
            self
        }
    }

    impl SetCacheTime for ActiveModelEx {
        fn set_cache_time(self, cache_time: ChronoUnixTimestamp) -> Self {
            self.set_last_modified(cache_time)
        }
    }

    impl IntoActiveModel<ActiveModel> for Repository {
        fn into_active_model(self) -> ActiveModel {
            todo!()
        }
    }
}

/// Stores the top-level Release files.
/// This means those in a suite directory, for a structured repository.
/// In a flat repository, it is located in the repository directory.
pub mod release {
    use crate::cache::orm::{GetCacheTime, SetCacheTime};
    use sea_orm::compound::HasMany;
    use sea_orm::entity::prelude::*;
    use macros::partial_model_trait_impl;
    use crate::http::release_file::ReleaseFetchData;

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

    partial_model_trait_impl! {
        ReleaseFetchData {
            url => String,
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
