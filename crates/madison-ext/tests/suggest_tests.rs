
mod common;

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use futures::StreamExt;
use madison_ext::{Args, SuggestibleField, collection_coords, package_filter, run, suggest};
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

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn test_suggest_deduplicates_results() {
    let test = LocalMirrorTestEnv::set_up().await;

    // Execute
    let mut suggestions = suggest::<true>(
        &test.run_env,
        Args {
            url: test.transform_url(TEST_QUERY_URL).to_string(),
            sca: CollectionFilter { 
                suite: vec!["stable".to_owned()], 
                component: vec!["main".to_owned()],
                architecture: vec!["amd64".to_owned(), "aarch64".to_owned()],
            },
            packages: PackageFilter::default(),
        },
        SuggestibleField::Packages(package_filter::SuggestibleField::PackageNames("bash".to_string())),
    )
    .await
    .unwrap().map(|x| x.unwrap());

    let mut encountered = HashSet::new();
    while let Some(s) = suggestions.next().await {
        let is_new = encountered.insert(s);
        assert!(is_new);
    }
    assert!(!encountered.is_empty());
}

#[tokio::test]
#[test_log::test]
async fn test_suggest_respects_max_count() {
    let test = LocalMirrorTestEnv::set_up().await;

    // Execute
    let mut suggestions = suggest::<true>(
        &test.run_env,
        Args {
            url: test.transform_url(TEST_QUERY_URL).to_string(),
            sca: CollectionFilter { 
                suite: vec!["stable".to_owned()], 
                component: vec!["main".to_owned()],
                architecture: vec!["amd64".to_owned(), "aarch64".to_owned()],
            },
            packages: PackageFilter::default(),
        },
        SuggestibleField::Packages(package_filter::SuggestibleField::PackageNames("".to_string())),
    )
    .await
    .unwrap().map(|x| x.unwrap());

    assert_eq!(suggestions.count().await, 1000);
}