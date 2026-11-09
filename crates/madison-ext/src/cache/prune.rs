use crate::cache::path_rules::all_cached_hashes;
use crate::cache::{orm::package_index_ref, path_rules::hash_to_path};
use futures::future::join_all;
use sea_orm::{ColumnTrait as _, ConnectionTrait, EntityTrait as _, QueryFilter as _, QuerySelect as _};

/// Delete any package indexes not referenced by the database.
pub async fn prune_package_indexes(db: &impl ConnectionTrait) -> anyhow::Result<()> {

    let on_local_fs = all_cached_hashes().await?;

    let hashes_in_db: Vec<String> = package_index_ref::Entity::find()
        .select_only()
        .column(package_index_ref::Column::Hash)
        .filter(package_index_ref::Column::Hash.is_in(on_local_fs))
        .distinct()
        .into_tuple()
        .all(db)
        .await?;

    join_all( // run all even if one errors
        hashes_in_db.iter()
        .map(|x| hash_to_path(x))
        .map(tokio::fs::remove_file)
    ).await
        .into_iter()
        .try_for_each(|x| x)
        .map_err(Into::into)
}
