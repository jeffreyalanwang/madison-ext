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
        .map(|hash| hash_to_path(&hash))
        .map(|path| tokio::fs::remove_file(path))
    ).await
        .into_iter()
        .map(|result| result.map_err(Into::into))
        .collect()
}
