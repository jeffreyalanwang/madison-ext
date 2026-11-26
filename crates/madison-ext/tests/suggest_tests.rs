
mod common;

use madison_ext::{Args, SuggestibleField, run, suggest};
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;

use crate::common::{TEST_URL, TestEnv};

/// After a `run` populates the cache, URL suggestions are served from it
/// without any network access (`WITH_FETCH = false`).
#[tokio::test]
#[test_log::test]
async fn suggest_url_from_cache() {
    let test = TestEnv::set_up().await;

    // Populate the repo index cache.
    let args = Args {
        url: TEST_URL.to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };
    let _ = run(&test.run_env, args).await.unwrap();

    // Execute
    let suggestions = suggest::<false>(
        &test.run_env,
        Args {
            url: "".to_string(),
            sca: CollectionFilter::default(),
            packages: PackageFilter::default(),
        },
        SuggestibleField::Url("".to_string()),
    )
    .await
    .unwrap();

    assert_eq!(suggestions.len(), 1);
    let suggestion = suggestions.into_iter().first().unwrap();
    assert_eq!(
        suggestion, 
        TEST_URL,
        "expected the cached repo URL to be suggested, got {suggestions:?}",
    );
}
