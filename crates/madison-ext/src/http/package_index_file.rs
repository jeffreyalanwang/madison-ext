use crate::{consts::{BZ2_EXTENSIONS, GZ_EXTENSIONS, XZ_EXTENSIONS}, http::HTTP_CLIENT};
use stream_util::async_files::BytesTryStreamExt as _;
use anyhow::Context;
use async_compression::futures::bufread::{BzDecoder, GzipDecoder, XzDecoder};
use futures::{AsyncBufRead, AsyncRead};
use reqwest::Response;
use std::pin::Pin;
use url::Url;

fn decompress_by_basename<'read>(basename: &str, buf_read: impl AsyncBufRead + Send + 'read) -> Pin<Box<dyn AsyncRead + Send + 'read>> {
    match basename {
        _ if XZ_EXTENSIONS.iter().any(|ext| basename.ends_with(ext)) => {
            Box::pin(XzDecoder::new(buf_read))
        }
        _ if GZ_EXTENSIONS.iter().any(|ext| basename.ends_with(ext)) => {
            Box::pin(GzipDecoder::new(buf_read))
        }
        _ if BZ2_EXTENSIONS.iter().any(|ext| basename.ends_with(ext)) => {
            Box::pin(BzDecoder::new(buf_read))
        }
        _ => {
            Box::pin(buf_read)
        }
    }
}

/// Fetches the file and returns its stream (handling the decompression if necessary).
/// Does not process; this is handled by the caller.
pub async fn fetch(url: Url) -> anyhow::Result<impl AsyncRead + Send> {
    let basename = url.path_segments().unwrap()
        .rfind(|s| !s.is_empty())
        .context("Expected a URL with a basename")?
        .to_string();

    let response_bytes = HTTP_CLIENT.get(url)
        .send()
        .await
        .and_then(Response::error_for_status)?
        .bytes_stream();
    
    let buf_read = response_bytes.into_boxed_buf_read();
    let decompressed = decompress_by_basename(&basename, buf_read);
    Ok(decompressed)
}