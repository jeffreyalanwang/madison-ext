
mod common;

use crate::common::{MockServerTestEnv, set_up};
use madison_ext::{run, Args, SuggestibleField};
use madison_ext::suggest;
use test_fixtures::unpack_data_file;
use url::Url;
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;

/// After a `run` populates the cache, URL suggestions are served from it
/// without any network access (`WITH_FETCH = false`).
#[tokio::test]
#[test_log::test]
async fn suggest_url_from_cache() {
    unpack_data_file!(
        _file, "Packages";
        source_url: Url, |url: String| url.parse().unwrap();
    );
    let MockServerTestEnv { base_url, run_env, served, .. } = set_up().await;
    let url = base_url.join(source_url.path()).unwrap().to_string();

    // Populate the repo index cache.
    let args = Args {
        url,
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    let _ = run(&run_env, args).await.unwrap();

    // Execute
    let suggestions = suggest::<false>(
        &run_env,
        Args {
            url: "".to_string(),
            sca: CollectionFilter::default(),
            packages: PackageFilter::default(),
        },
        SuggestibleField::Url("http://127.0.0.1".to_string()),
    )
    .await
    .unwrap();

    assert!(
        suggestions.iter().any(|u| u.starts_with("http://127.0.0.1")),
        "expected the cached repo URL to be suggested, got {suggestions:?}",
    );
}
