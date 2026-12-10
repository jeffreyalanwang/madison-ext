use crate::request::*;
use crate::response::StreamResponse;
use axum::Router;
use axum::extract::State;
use std::sync::Arc;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;

pub fn app(env: madison_ext::Env) -> Router {
    use axum::routing::get;

    Router::new()
        .route("/query", get(query))
        .route("/suggest", get(suggest))
        .with_state(Arc::new(env))
        .layer(CorsLayer::permissive())
        .layer(CompressionLayer::new())
        .layer(CatchPanicLayer::new())
}

#[axum::debug_handler]
async fn query(
    State(env): State<Arc<madison_ext::Env>>,
    QueryArgs(args): QueryArgs,
) -> StreamResponse {
    madison_ext::run(&env, args).await.into()
}

#[axum::debug_handler]
async fn suggest(
    State(env): State<Arc<madison_ext::Env>>,
    SuggestArgs(args, suggest): SuggestArgs,
) -> StreamResponse {
    madison_ext::suggest::<true>(&env, args, suggest).await.into()
}
