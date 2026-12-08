
mod common;

use std::sync::atomic::Ordering;
use futures::StreamExt;
use madison_ext::{Args, SuggestibleField, collection_coords, run, suggest};
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;

use crate::common::{LocalMirrorTestEnv, TEST_QUERY_URL, TEST_RESOLVED_URL};

/// After a `run` populates the cache, URL suggestions are served from it
/// without any network access (`WITH_FETCH = false`).
#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn suggest_url_from_cache() {
    let test = LocalMirrorTestEnv::set_up().await;

    // Populate the repo index cache.
    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };
    run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap())
        .for_each(|_| async {}).await;

    // Execute
    let suggestions: Vec<_> = suggest::<false>(
        &test.run_env,
        Args {
            url: "".to_string(),
            sca: CollectionFilter::default(),
            packages: PackageFilter::default(),
        },
        SuggestibleField::Url("".to_string()),
    )
    .await
    .unwrap().map(|x| x.unwrap())
    .collect().await;

    let suggestion = {
        assert_eq!(suggestions.len(), 1);
        suggestions.into_iter().next().unwrap()
    };

    assert_eq!(
        suggestion, test.transform_url(TEST_RESOLVED_URL).as_ref(),
        "expected the cached repo URL to be suggested, got {suggestion:?}",
    );
}

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn suggest_with_fetch() {
    let test = LocalMirrorTestEnv::set_up().await;

    // Execute
    let suggestions: Vec<_> = suggest::<true>(
        &test.run_env,
        Args {
            url: test.transform_url(TEST_QUERY_URL).to_string(),
            sca: CollectionFilter::default(),
            packages: PackageFilter::default(),
        },
        SuggestibleField::Sca(collection_coords::SuggestibleField::Suite("stabl".to_string())),
    )
    .await
    .unwrap().map(|x| x.unwrap())
    .collect().await;

    assert!(suggestions.len() > 0);
    for suggestion in suggestions {
        assert!(suggestion.starts_with("stable"))
    }
    assert!(test.served.load(Ordering::SeqCst) < 100, "Should not have served package index files")
}
