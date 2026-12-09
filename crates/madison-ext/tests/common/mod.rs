#![allow(dead_code)]

use std::sync::{Arc, atomic::AtomicUsize};

use madison_ext::CacheGuard;
use reqwest::IntoUrl;
use test_fixtures::local_mirror::ServerGuard;
use url::Url;

/// URL is a child directory of a structured repository.
pub const TEST_QUERY_URL: &str = "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/";

/// The URL that should actually be found in cache.
pub const TEST_RESOLVED_URL: &str = "https://deb.debian.org/debian/dists/";

pub const TEST_QUERY_PACKAGES: [&str; 2] = [
    "0ad",
    "ocaml",
];

pub const NVIDIA_QUERY_URL: &str = "https://developer.download.nvidia.com/compute/cuda/repos/ubuntu2604/x86_64/";

pub struct BasicTestEnv {
    pub run_env: madison_ext::Env,

    #[allow(unused)]
    cache_guard: CacheGuard,
}

impl Drop for BasicTestEnv {
    fn drop(&mut self) {
        // by declaration,
        // [cache_guard] will be dropped
    }
}

impl BasicTestEnv {
    pub async fn set_up() -> Self {
        let (run_env, cache_guard) = madison_ext::Env::auto_id_test().await;
        Self {
            run_env,
            cache_guard,
        }
    }

    pub fn transform_url(&self, url: impl IntoUrl) -> Url {
        url.into_url().unwrap()
    }
}

pub struct LocalMirrorTestEnv {
    pub url: Url,

    pub served: Arc<AtomicUsize>,

    pub run_env: madison_ext::Env,

    #[allow(unused)]
    server_guard: ServerGuard,

    #[allow(unused)]
    cache_guard: CacheGuard,
}

impl Drop for LocalMirrorTestEnv {
    fn drop(&mut self) {
        // by declaration,
        // [server_guard] will be dropped,
        // and then [cache_guard]
    }
}

impl LocalMirrorTestEnv {
    pub async fn set_up() -> Self {
        let (url, served, server_guard) = test_fixtures::local_mirror::set_up().await;
        let (run_env, cache_guard) = madison_ext::Env::auto_id_test().await;
        Self {
            url,
            served,
            run_env,
            server_guard,
            cache_guard,
        }
    }

    pub fn transform_url(&self, url: impl IntoUrl) -> Url {
        let url = url.into_url().unwrap();
        let url_path = url.path();
        self.url.join(url_path).unwrap()
    }
}