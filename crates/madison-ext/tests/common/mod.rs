use madison_ext::CacheGuard;

/// URL is a child directory of a structured repository.
pub const TEST_URL: &str = "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/";

pub const TEST_QUERY_PACKAGES: [&str; 2] = [
    "0ad",
    "ocaml",
];

pub struct TestEnv {
    pub run_env: madison_ext::Env,

    #[allow(unused)]
    cache_guard: CacheGuard,
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        // by declaration,
        // [cache_guard] will be dropped
    }
}

impl TestEnv {
    pub async fn set_up() -> TestEnv {
        let (run_env, cache_guard) = madison_ext::Env::auto_id_test().await;
        TestEnv {
            run_env,
            cache_guard,
        }
    }
}