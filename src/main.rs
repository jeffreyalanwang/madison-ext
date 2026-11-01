use url::Url;
use crate::{cache::release_file_cache::get_cached_package_indexes, util::collection_coords::CollectionFilter};

mod transform_deb_822;
mod util;
mod http;
mod cache;

#[cfg(test)]
mod test_fixtures;

fn main() {
    println!("Hello, world!");
}

#[derive(Debug, Clone)]
struct SuggestArgs<const ALLOW_NETWORK_REQUEST: bool> {
    url: Url,
    suite: String,
    component: String,
    architecture: String,
    package_name: String,
}

enum Suggestable {
    Suite, Component, Architecture, PackageName
}

#[derive(Debug, Clone)]
struct RunArgs<Filt: CollectionFilter> {
    url: Url,
    sca: Filt,
    package_names: Vec<String>,
    source_and_binary: bool,
}

fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(_args: SuggestArgs<ALLOW_NETWORK_REQUESTS>, _suggest: Suggestable) {
    
}

async fn run(args: RunArgs<impl CollectionFilter>) {
    let files = get_cached_package_indexes(args.url, args.sca).await?;
    exec_madison(files, args.source_and_binary).await?
    // note that file descriptors are dropped by end of this scope
}

async fn exec_madison(files: Vec<tokio::fs::File>, source_and_binary: bool) {



}
