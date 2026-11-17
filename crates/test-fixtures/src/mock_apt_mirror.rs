use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::unpack_data_file;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, Uri};
use axum::middleware::Next;
use axum::response::Response;
use url::Url;

/// Spawns the mock repository on an ephemeral port.
///
/// Returns the base URL to hand to [`run`] (`http://<addr>/debian/`), a counter
/// of successfully served responses, and a guard that stops the server on drop.
pub async fn spawn_repo_server() -> (Url, Arc<AtomicUsize>, ServerGuard) {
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
    let Some(basename) = uri.path().split('/').next_back() else {
        return Err(StatusCode::NOT_FOUND);
    };

    unpack_data_file!(
        file, basename, file_to_response_body;
        source_url: Url, |url: String| url.parse().unwrap();
    );

    if source_url.path() != uri.path() {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(file)
}

fn file_to_response_body(mut file: impl Read) -> Body {
    let mut out = String::new();
    file.read_to_string(&mut out).unwrap();
    out.into()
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
        println!("Server aborted");
    }
}
