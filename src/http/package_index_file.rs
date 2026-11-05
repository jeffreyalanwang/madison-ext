use std::pin::Pin;
use anyhow::Context;
use async_compression::futures::bufread::{XzDecoder, GzipDecoder, BzDecoder};
use futures::{AsyncBufRead, AsyncRead};
use reqwest::Response;
use url::Url;
use crate::{consts::{BZ2_EXTENSIONS, GZ_EXTENSIONS, XZ_EXTENSIONS}, http::HTTP_CLIENT, util::bytes_try_stream_ext::BytesTryStreamExt as _};

fn decompress_by_basename<'read>(basename: &str, buf_read: impl AsyncBufRead + 'read) -> Pin<Box<dyn AsyncRead + 'read>> {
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

pub async fn fetch_package_index_file(url: Url) -> anyhow::Result<impl AsyncRead> {
    let basename = url.path_segments().unwrap()
        .into_iter()
        .filter(|s| !s.is_empty())
        .last()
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