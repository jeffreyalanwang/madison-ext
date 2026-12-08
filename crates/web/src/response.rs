use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_streams::StreamBodyAs;
use futures::{Stream, TryStreamExt};
use serde::Serialize;

pub struct StreamResponse(Result<StreamBodyAs<'static>, StatusCode>);

impl<St, T> From<anyhow::Result<St>> for StreamResponse
where
    St: Stream<Item = Result<T, anyhow::Error>> + Send + 'static,
    T: Serialize + Send + Sync + 'static,
{
    fn from(value: anyhow::Result<St>) -> Self {
        StreamResponse(match value {
            Ok(stream) => {
                let stream = stream.map_err(axum::Error::new);

                // Note that we silently discard errors that arise
                // in the middle of the stream
                let body = StreamBodyAs::json_array_with_errors(stream);

                Ok(body)
            }
            Err(error) => {
                log::error!("{:?}", error);
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        })
    }
}

impl IntoResponse for StreamResponse {
    fn into_response(self) -> axum::response::Response {
        self.0.into_response()
    }
}
