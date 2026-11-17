use chrono::Local;
use madison_ext::CacheGuard;
use short_id::short_id_with_bytes;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use test_fixtures::mock_apt_mirror::{ServerGuard, spawn_repo_server};
use url::Url;

fn test_id() -> String {
    let a = Local::now().to_rfc3339();
    let b = short_id_with_bytes(6).unwrap();
    let out = format!("{a}_{b}");
    println!("Generated test ID: {out}");
    out
}

pub struct MockServerTestEnv {
    pub test_id: String,
    pub base_url: Url,
    
    pub served: Arc<AtomicUsize>,
    pub run_env: madison_ext::Env,

    mirror_guard: ServerGuard,
    cache_guard: CacheGuard,
}

impl MockServerTestEnv {
    /// Graft the path of the web server URL to 
    /// the URL where the mock server is serving it.
    pub fn mock_server_url(&self, web_url: Url) -> Url {
        self.base_url.join(web_url.path()).unwrap()
    }
}

impl Drop for MockServerTestEnv {
    fn drop(&mut self) {
        // by declaration order, 
        // [mirror_guard] will be dropped,
        // and then [cache_guard]
    }
}

impl MockServerTestEnv {
    pub async fn set_up() -> MockServerTestEnv {
        let test_id = test_id();
        let (base_url, served, mirror_guard) = spawn_repo_server().await;
        let (run_env, cache_guard) = madison_ext::Env::test(&test_id).await;
        MockServerTestEnv {
            test_id,
            base_url,
            served,
            run_env,
            mirror_guard,
            cache_guard,
        }
    }
}