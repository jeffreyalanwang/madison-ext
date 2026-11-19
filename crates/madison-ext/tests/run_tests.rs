//! End-to-end integration tests for the public API of `madison_ext`.
//!
//! These drive the real pipeline exercised by [`madison_ext::run`] (and, under
//! the `suggest` feature, [`madison_ext::suggest`]): fuzzy-resolve a repository
//! URL, fetch the `Release`/`InRelease` file over HTTP, select the package index
//! files it references, fetch + decompress + cache them, then parse and filter
//! the packages.

mod common;

use crate::common::{TEST_QUERY_PACKAGES, TEST_URL, TestEnv};
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;
use madison_ext::{Args, Deb822Item, Deb822Value, run};
use std::collections::HashSet;

fn package_name(package: &Deb822Item) -> String {
    package.into_iter().find_map(|(key, value)| {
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

#[tokio::test]
#[test_log::test]
async fn default_args() {
    let test = TestEnv::set_up().await;
    
    let args = Args {
        url: TEST_URL.to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    // Execute
    let result_packages = run(&test.run_env, args).await.unwrap();

    // Assert
    log::info!("{result_packages:#?}");
    let result_packages_set: HashSet<_> = result_packages.iter().map(package_name).collect();
    
    todo!(r#"
        assert_eq!(result_packages_set, package_names, "expected one item per package");
    "#);
}

/// A package-name filter restricts results to the matching stanza.
#[tokio::test]
#[test_log::test]
async fn filters_by_package_name() {
    todo!();
    let test = TestEnv::set_up().await;

    let package_names: Vec<_> = TEST_QUERY_PACKAGES.iter().map(ToString::to_string).collect();
    let args = Args {
        url: TEST_URL.to_string(),
        sca: CollectionFilter::default(),
        packages: PackageFilter {
            package_names: package_names.clone(),
            source_and_binary: false,
        },
    };
    
    // Execute
    let packages = run(&test.run_env, args).await.unwrap();

    // Assert
    let actual_package_names: Vec<String> = packages.iter().map(package_name).collect();
    assert_eq!(actual_package_names, package_names);
}

/// A second `run` within the cache window reuses cached data: no further
/// successful fetches occur, and the result is identical.
#[tokio::test]
#[test_log::test]
async fn uses_cache_on_second_call() {
    todo!();
    // let test = TestEnv::set_up().await;
    
    // // Execute
    // let args = Args {
    //     url: TEST_URL.to_string(),
    //     sca: CollectionFilter::default(),
    //     packages: PackageFilter::default(),
    // };

    // let first = run(&test.run_env, args.clone()).await.unwrap();
    // let served_after_first = test.served.load(Ordering::SeqCst);
    // assert_eq!(served_after_first, 2);

    // let second = run(&test.run_env, args.clone()).await.unwrap();
    // let served_after_second = test.served.load(Ordering::SeqCst);

    // // Assert
    // assert_eq!(first.len(), second.len());
    // assert_eq!(
    //     served_after_first, served_after_second,
    //     "second run should serve nothing new from the network",
    // );
}
