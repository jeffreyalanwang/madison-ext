use crate::request::*;
use axum::http::StatusCode;
use axum::{Json, Router};
use madison_ext::Deb822Item;

pub fn app() -> Router {
    use axum::routing::get;

    Router::new()
    .route("/query", get(query))
    .route("/suggest", get(suggest))
    .layer(tower_http::compression::CompressionLayer::new())
    .layer(tower_http::catch_panic::CatchPanicLayer::new())
}

async fn query(QueryArgs(args): QueryArgs) -> Result<Json<Vec<Deb822Item>>, StatusCode> {
    match madison_ext::run(args).await {
        Ok(r) => Ok(Json(r)),
        Err(error) => {
            println!("{:?}", error);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

async fn suggest(SuggestArgs(args, suggest): SuggestArgs) -> Result<Json<Vec<String>>, StatusCode> {
    match madison_ext::suggest::<true>(args, suggest).await {
        Ok(r) => Ok(Json(r)),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}
