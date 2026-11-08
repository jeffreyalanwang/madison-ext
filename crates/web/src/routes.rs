use crate::request::*;
use axum::{Json, Router};
use axum::http::StatusCode;
use madison_ext::Deb822Items;

pub fn app() -> Router {
    use axum::routing::get;

    Router::new()
    .route("/query", get(query))
    .route("/suggest", get(suggest))
    .layer(tower_http::compression::CompressionLayer::new())
    .layer(tower_http::catch_panic::CatchPanicLayer::new())
}

async fn query(QueryArgs(args): QueryArgs) -> Result<Json<Deb822Items>, StatusCode> {
    match madison_ext::run(args).await {
        Ok(r) => Ok(Json(r)),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

async fn suggest(SuggestArgs(args, suggest): SuggestArgs) -> Result<Json<Vec<String>>, StatusCode> {
    match madison_ext::suggest(args, suggest).await {
        Ok(r) => Ok(Json(r)),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}
