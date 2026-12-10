use axum_server::tls_rustls::RustlsAcceptor;
use axum_server::tls_rustls::RustlsConfig;
use clap::Parser;
use clap::ValueHint;
use std::net::SocketAddr;
use std::path::PathBuf;

mod routes;
mod request;
mod response;

#[derive(Debug, Parser)]
pub struct Cli {

    #[arg(
        long,
        env,
        value_hint = ValueHint::DirPath,
        default_value = "/var/tmp/madison-ext/",
    )]
    pub cache_dir: PathBuf,

    #[arg(
        long,
        long = "bind",
        env,
        default_value = "0.0.0.0:8000",
    )]
    pub bind_addr: SocketAddr,

    #[arg(
        long,
        env,
        value_hint = ValueHint::FilePath,
    )]
    pub tls_cert: PathBuf,

    #[arg(
        long,
        env,
        value_hint = ValueHint::FilePath,
    )]
    pub tls_key: PathBuf,

}

fn init_logging() {
    use tracing::level_filters::LevelFilter;
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::builder()
            .with_default_directive(LevelFilter::INFO.into())
            .from_env_lossy()
        )
        .with_writer(std::io::stderr)
        .without_time()
        .with_target(false)
        .init()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging();

    let Cli { cache_dir, bind_addr, tls_cert, tls_key } = Cli::parse();

    let tls_config = RustlsConfig::from_pem_file(tls_cert, tls_key).await?;
    let env = madison_ext::Env::init(cache_dir).await?;

    axum_server::bind(bind_addr)
        .acceptor(RustlsAcceptor::new(tls_config))
        .serve(routes::app(env).into_make_service())
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::sync::LazyLock;
    use futures::StreamExt;
    use reqwest_streams::JsonStreamResponse;
    use tokio::task::JoinHandle;

    /// Select a port, initialize a fresh cache directory,
    /// and return a guard that, on drop, cleans up.
    async fn set_up() -> (SocketAddr, impl Drop) {
        // TCP listener
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        // Env + cache delete guard
        let port_no = addr.port().to_string();
        let (env, delete_guard) = madison_ext::Env::test(&*port_no).await;

        // Start Axum server
        let server_handle = tokio::spawn(
            axum_server::from_tcp(listener).unwrap()
            .serve(routes::app(env).into_make_service())
        );

        // Guard drops server, then cleans up FS
        struct Guard<T, U>(JoinHandle<T>, U);
        impl<T, U> Drop for Guard<T, U> {
            fn drop(&mut self) {
                self.0.abort();
                // [self.1] drops manually after this
            }
        }
        let guards = Guard(server_handle, delete_guard);

        (addr, guards)
    }

    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| reqwest::Client::new());

    type JsonPackage = HashMap<String, serde_json::Value>;

    #[tokio::test(flavor = "multi_thread")]
    #[test_log::test]
    async fn test_query() {
        let (addr, _guard) = set_up().await;

        let response = CLIENT
            .get(format!("http://{}/query", addr))
            .query(&[
                ("url", "https://deb.debian.org/debian/dists/stable/main/source/"),
            ])
            .send().await.unwrap()
            .json_array_stream::<JsonPackage>(usize::MAX);

        let response_len = response.count().await;
        assert!(response_len > 100_000);
    }
}
