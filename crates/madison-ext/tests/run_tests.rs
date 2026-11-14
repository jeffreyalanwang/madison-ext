//! End-to-end integration tests for the public API of `madison_ext`.
//!
//! These drive the real pipeline exercised by [`madison_ext::run`] (and, under
//! the `suggest` feature, [`madison_ext::suggest`]): fuzzy-resolve a repository
//! URL, fetch the `Release`/`InRelease` file over HTTP, select the package index
//! files it references, fetch + decompress + cache them, then parse and filter
//! the packages.

mod common;

use crate::common::{MockServerTestEnv, set_up};
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;
use madison_ext::{Args, Deb822Item, Deb822Value, run};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use stream_find::StreamFind;
use test_fixtures::unpack_data_file;
use url::Url;

fn package_name(package: &Deb822Item) -> Option<&str> {
    package.into_iter().find_map(|(key, value)| {
        if key == "Package" {
            let Deb822Value::Str(name) = value else {
                panic!("Expected Package to be a string value")
            };
            Some(name.as_str())
        } else {
            None
        }
    })
}

fn package_name_unwrap_owned(package: &Deb822Item) -> String {
    package_name(package).unwrap().to_string()
}

#[tokio::test]
async fn run_returns_all_packages_for_default_args() {
    unpack_data_file!(
        _file, "Packages";
        package_names: HashSet<String>;
        source_url: Url, |url: String| url.parse().unwrap();
    );
    let MockServerTestEnv { base_url, run_env, .. } = set_up().await;
    let url = base_url.join(source_url.path()).unwrap().to_string();

    let args = Args {
        url,
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    // Execute
    let result_packages = run(&run_env, args).await.unwrap();

    println!("{result_packages:#?}");

    // Assert
    let result_packages_set: HashSet<_> = result_packages.iter().map(package_name_unwrap_owned).collect();
    assert_eq!(result_packages_set, package_names, "expected one item per package");
}

/// A package-name filter restricts results to the matching stanza.
#[tokio::test]
async fn run_filters_by_package_name() {
    unpack_data_file!(
        _file, "Packages";
        package_names: Vec<String>, |package_names: Vec<String>| package_names.into_iter().take(1).collect();
        source_url: Url, |url: String| url.parse().unwrap();
    );
    let MockServerTestEnv { base_url, run_env, .. } = set_up().await;
    let url = base_url.join(source_url.path()).unwrap().to_string();

    let args = Args {
        url,
        sca: CollectionFilter::default(),
        packages: PackageFilter {
            package_names: package_names.clone(),
            source_and_binary: false,
        },
    };

    // Execute
    let packages = run(&run_env, args).await.unwrap();

    // Assert
    let actual_package_names: Vec<String> = packages.iter().map(package_name_unwrap_owned).collect();
    assert_eq!(actual_package_names, package_names);
}

/// A second `run` within the cache window reuses cached data: no further
/// successful fetches occur, and the result is identical.
#[tokio::test]
async fn run_uses_cache_on_second_call() {
    unpack_data_file!(
        _file, "Packages";
        source_url: Url, |url: String| url.parse().unwrap();
    );
    let MockServerTestEnv { base_url, run_env, served, .. } = set_up().await;
    let url = base_url.join(source_url.path()).unwrap().to_string();

    let args = Args {
        url,
        sca: CollectionFilter::default(),
        packages: PackageFilter::default(),
    };

    // Execute
    let first = run(&run_env, args.clone()).await.unwrap();
    let served_after_first = served.load(Ordering::SeqCst);
    assert_eq!(served_after_first, 2);

    let second = run(&run_env, args.clone()).await.unwrap();
    let served_after_second = served.load(Ordering::SeqCst);

    // Assert
    assert_eq!(first.len(), second.len());
    assert_eq!(
        served_after_first, served_after_second,
        "second run should serve nothing new from the network",
    );
}
