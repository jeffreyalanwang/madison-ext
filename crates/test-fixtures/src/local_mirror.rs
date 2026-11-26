use std::io::ErrorKind::NotFound;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::sync::atomic::{AtomicUsize, Ordering};
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, Uri};
use axum::middleware::Next;
use axum::response::Response;
use tokio::io::AsyncRead;
use tokio_util::io::ReaderStream;
use url::Url;

/// See `/scripts/build_local_mirror.sh`.
static LOCAL_MIRROR_ROOT_DIR: LazyLock<PathBuf> = LazyLock::new(|| 
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("resources")
    .join("ftp.debian.org")
);

/// Spawns the mock repository on an ephemeral port.
///
/// Returns the base URL to hand to [`run`] (`http://<addr>/debian/`), a counter
/// of successfully served responses, and a guard that stops the server on drop.
pub async fn set_up() -> (Url, Arc<AtomicUsize>, ServerGuard) {
    assert!(LOCAL_MIRROR_ROOT_DIR.exists());

    let served = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .fallback(handler)
        .layer(
            axum::middleware::from_fn_with_state(served.clone(), counter_layer)
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = http_base_url(&listener);
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (base_url, served, ServerGuard(handle))
}

fn http_base_url(listener: &tokio::net::TcpListener) -> Url {
    let s = format!("http://{}/", listener.local_addr().unwrap());
    Url::parse(&s).unwrap()
}

async fn handler(uri: Uri) -> Result<Body, StatusCode> {
    let uri_path = uri.path().strip_prefix('/').unwrap(); // make it a relative path
    let file_path = LOCAL_MIRROR_ROOT_DIR.join(uri_path);

    let file_path = if file_path.is_dir() {
        file_path.join("index.html")
    } else {
        file_path
    };

    let file = match tokio::fs::File::open(file_path).await {
        Ok(file) => {
            log::info!("Serving file for request to URL {uri}");
            file
        },
        Err(error) if error.kind() == NotFound => {
            log::info!("Returning 404 for request to URL {uri}");
            return Err(StatusCode::NOT_FOUND);
        }
        Err(error) => {
            log::error!("{error}");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    Ok(file_to_response_body(file))
}

fn file_to_response_body(file: impl AsyncRead + Send + 'static) -> Body {
    let file_stream = ReaderStream::new(file);
    Body::from_stream(file_stream)
}

/// Counter tracks number of successfully served (HTTP 200) responses. 404s are not counted,
/// which keeps the count deterministic regardless of which of the several
/// speculative `Release`/`InRelease` probe URLs happen to complete before the
/// resolver short-circuits on the first success.
async fn counter_layer(
    State(state): State<Arc<AtomicUsize>>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let response = next.run(request).await;
    if response.status().is_success() {
        state.fetch_add(1, Ordering::SeqCst);
    }
    Ok(response)
}

/// Used to abort the background server task when dropped.
pub struct ServerGuard(tokio::task::JoinHandle<()>);
impl Drop for ServerGuard {
    fn drop(&mut self) {
        self.0.abort();
        log::info!("Server terminated");
    }
}
