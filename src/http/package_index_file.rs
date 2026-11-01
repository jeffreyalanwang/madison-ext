use async_compression::tokio::bufread::{XzDecoder, GzipDecoder, BzDecoder};
use futures::AsyncBufRead;
use reqwest::Response;
use url::Url;
use crate::{http::HTTP_CLIENT, util::bytes_try_stream_ext::BytesTryStreamExt as _};

fn decompress_by_basename(basename: &str, buf_read: impl AsyncBufRead) -> Box<dyn AsyncBufRead> {
    match basename {
        _ if basename.ends_with(".xz") => {
            Box::new(XzDecoder::new(buf_read))
        }
        _ if basename.ends_with(".gz") => {
            Box::new(GzipDecoder::new(buf_read))
        }
        _ if basename.ends_with(".bz2") || basename.ends_with(".bzip2") => {
            Box::new(BzDecoder::new(buf_read))
        }
        _ => {
            Box::new(buf_read)
        }
    }
}

pub async fn fetch_package_index_file(url: Url) -> Result<impl AsyncBufRead, reqwest::Error> {
    let basename = url.path_segments().unwrap()
        .into_iter()
        .filter(|s| !s.is_empty())
        .last()
        .ok_or("Expected a URL with a basename")?;

    let response_bytes = HTTP_CLIENT.get(url)
        .send()
        .await
        .and_then(Response::error_for_status)?
        .bytes_stream();
    
    let buf_read = response_bytes.into_boxed_buf_read();
    let decompressed = decompress_by_basename(basename, buf_read);
    Ok(decompressed)
}