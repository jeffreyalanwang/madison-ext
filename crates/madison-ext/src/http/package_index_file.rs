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

#[cfg(test)]
mod tests {
    use futures::AsyncReadExt as _;
    use test_case::test_case;

    const URL: &str = "https://deb.debian.org/debian/dists/stable/non-free-firmware/binary-arm64/Packages";

    #[test_case(".gz" ; "gz compressed response")]
    #[test_case(".xz" ; "xz compressed response")]
    #[test_log::test]
    #[tokio::test]
    async fn test_fetch(extension: &str) {
        let url = format!("{URL}{extension}").parse().unwrap();
        let mut file = super::fetch(url).await.unwrap();

        let mut v = Vec::new();
        let _ = file.read_to_end(&mut v).await.unwrap();
        let s = String::from_utf8(v).unwrap(); // asserts that it is valid UTF-8, so probably not still compressed

        log::info!("{s}");
        assert!(s.len() > 0);
        assert!(s.contains("Package"));
    }

}
