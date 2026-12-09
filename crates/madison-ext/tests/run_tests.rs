//! End-to-end integration tests for the public API of `madison_ext`.
//!
//! These drive the real pipeline exercised by [`madison_ext::run`] (and, under
//! the `suggest` feature, [`madison_ext::suggest`]): fuzzy-resolve a repository
//! URL, fetch the `Release`/`InRelease` file over HTTP, select the package index
//! files it references, fetch + decompress + cache them, then parse and filter
//! the packages.

mod common;

use crate::common::{BasicTestEnv, LocalMirrorTestEnv, NVIDIA_QUERY_URL, TEST_QUERY_PACKAGES, TEST_QUERY_URL};
use futures::StreamExt;
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;
use madison_ext::{Args, Deb822Document, Deb822Value, run};
use std::collections::HashSet;
use std::sync::atomic::Ordering;

fn package_name(package: &Deb822Document) -> String {
    package.iter().find_map(|(key, value)| {
        if key == "Package" {
            let Deb822Value::Str(name) = value else {
                panic!("Expected Package to be a string value")
            };
            Some(name.as_str())
        } else {
            None
        }
    }).unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn no_filters() {
    let test = LocalMirrorTestEnv::set_up().await;
    
    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    // Execute
    let result_packages = run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap());
    let result_package_names_set: HashSet<_> = result_packages
        .map(|x| package_name(&x))
        .collect().await;

    // Assert
    assert!(result_package_names_set.len() > 100_000);
}

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn filters_by_sca() {
    let test = LocalMirrorTestEnv::set_up().await;

    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter {
            suite: vec!["stable".to_string()], 
            component: vec!["main".to_string()], 
            architecture: vec!["amd64".to_string()],
        },
        packages: PackageFilter {
            package_names: vec![TEST_QUERY_PACKAGES.iter().map(ToString::to_string).next().unwrap()],
            source_and_binary: false,
        },
    };
    
    // Execute
    let packages: Vec<_> = run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap())
        .collect().await;

    // Assert
    log::info!("{packages:#?}");
    assert_eq!(packages.len(), 1);
}

/// A package-name filter restricts results to the matching stanza.
#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn filters_by_package_name() {
    let test = LocalMirrorTestEnv::set_up().await;

    let package_names: HashSet<_> = TEST_QUERY_PACKAGES.iter().map(ToString::to_string).collect();
    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter {
            package_names: package_names.iter().cloned().collect(),
            source_and_binary: false,
        },
    };
    
    // Execute
    let packages = run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap());
    let actual_package_names: HashSet<_> = packages
        .map(|x| package_name(&x))
        .collect().await;

    // Assert
    assert_eq!(actual_package_names, package_names);
}

/// A second `run` within the cache window reuses cached data: no further
/// successful fetches occur, and the result is identical.
#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn uses_cache_on_second_call() {
    let test = LocalMirrorTestEnv::set_up().await;

    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter {
            suite: vec!["stable".to_string()],
            component: vec!["main".to_string()],
            architecture: vec!["amd64".to_string()],
        },
        packages: PackageFilter {
            package_names: vec![TEST_QUERY_PACKAGES.iter().map(ToString::to_string).next().unwrap()],
            source_and_binary: false,
        },
    };

    // Initial request to populate cache
    let first = run(&test.run_env, args.clone()).await.unwrap();
    let first_len = first.count().await;
    let served_after_first = test.served.load(Ordering::SeqCst);
    assert!(first_len > 0);
    assert!(served_after_first >= 2);

    // Execute second call
    let second = run(&test.run_env, args.clone()).await.unwrap();
    let second_len = second.count().await;
    let served_after_second = test.served.load(Ordering::SeqCst);

    // Assert
    assert!(second_len > 0);
    assert_eq!(first_len, second_len);
    assert_eq!(
        served_after_first, served_after_second,
        "second run should serve nothing new from the network",
    );
}

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn returned_packages_include_sca_info() {
    let test = LocalMirrorTestEnv::set_up().await;

    let args = Args {
        url: test.transform_url(TEST_QUERY_URL).to_string(),
        sca: CollectionFilter {
            suite: vec!["stable".to_string()], 
            component: vec!["main".to_string()], 
            architecture: vec!["amd64".to_string()],
        },
        packages: PackageFilter {
            package_names: vec![TEST_QUERY_PACKAGES.iter().map(ToString::to_string).next().unwrap()],
            source_and_binary: false,
        },
    };
    
    // Execute
    let packages: Vec<_> = run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap())
        .collect().await;
    assert!(!packages.is_empty());

    // Assert
    log::info!("{packages:#?}");
    for package in packages {
        assert!(package.iter().any(|(key, _value)| key == "Suite"));
        assert!(package.iter().any(|(key, _value)| key == "Component"));
        assert!(package.iter().any(|(key, _value)| key == "Architecture"));
    }
}

#[tokio::test(flavor = "multi_thread")]
#[test_log::test]
async fn nvidia_live_repo_no_filters() {
    let test = BasicTestEnv::set_up().await;
    
    let args = Args {
        url: test.transform_url(NVIDIA_QUERY_URL).to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    // Execute
    let result_packages = run(&test.run_env, args)
        .await
        .unwrap().map(|x| x.unwrap());
    let count = result_packages
        .inspect(|x| log::info!("{}", package_name(x)))
        .count().await;

    // Assert
    assert!(count > 2_000, "Only found {count} packages");
}