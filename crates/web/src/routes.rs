use crate::request::*;
use axum::extract::State;
use axum::http::StatusCode;
use axum::{Json, Router};
use madison_ext::Deb822Document;
use std::sync::Arc;

pub fn app(env: madison_ext::Env) -> Router {
    use axum::routing::get;

    Router::new()
    .route("/query", get(query))
    .route("/suggest", get(suggest))
    .with_state(Arc::new(env))
    .layer(tower_http::compression::CompressionLayer::new())
    .layer(tower_http::catch_panic::CatchPanicLayer::new())
}

#[axum::debug_handler]
async fn query(
    State(env): State<Arc<madison_ext::Env>>,
    QueryArgs(args): QueryArgs,
) -> Result<Json<Vec<Deb822Document>>, StatusCode> {
    match madison_ext::run(&env, args).await {
        Ok(r) => Ok(Json(r)),
        Err(error) => {
            log::error!("{:?}", error);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[axum::debug_handler]
async fn suggest(
    State(env): State<Arc<madison_ext::Env>>,
    SuggestArgs(args, suggest): SuggestArgs,
) -> Result<Json<Vec<String>>, StatusCode> {
    match madison_ext::suggest::<true>(&env, args, suggest).await {
        Ok(r) => Ok(Json(r)),
        Err(error) => {
            log::error!("{:?}", error);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
