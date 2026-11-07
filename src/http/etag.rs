use crate::{consts::ETAG_KEY_HEADERS, http::{HTTP_CLIENT, ReqwestByteStream}};
use reqwest::{Url, header::HeaderMap};

pub enum CacheUpdate<St: ReqwestByteStream> {
    NoUpdate,
    Update {
        etag: Option<String>,
        body: St,
    }
}

pub(super) fn select_etag(headers: &HeaderMap) -> Option<&str> {
    ETAG_KEY_HEADERS.iter()
        .filter_map(|&s| headers.get(s))
        .next()?
        .to_str().ok()
}

/// Re-fetch the etag (transparently replacing with `last-modified`
/// header if `etag` not available), and return a byte stream if
/// a new value should be fetched.
pub async fn update_on_etag(url: Url, cached_etag: Option<&str>) -> reqwest::Result<CacheUpdate<impl ReqwestByteStream + 'static>> 
{
    let response = HTTP_CLIENT.get(url)
        .send()
        .await?
        .error_for_status()?;

    let new_etag = select_etag(response.headers());
    Ok(
        match (cached_etag, new_etag) {
            (Some(a), Some(b)) if a == b => {
                CacheUpdate::NoUpdate
            }
            _ => CacheUpdate::Update {
                etag: new_etag.map(Into::into), 
                body: response.bytes_stream(),
            }
        }
    )
}
