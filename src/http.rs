//! Utilities for fuzzy-resolving URLs, fetching data, and decompressing it.

use std::sync::LazyLock;
use futures::Stream;
use reqwest::Client;
use tokio_util::bytes::Bytes;

static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(|| Client::default());

trait ReqwestByteStream: Stream<Item = reqwest::Result<Bytes>> {}
impl<T> ReqwestByteStream for T where T: Stream<Item = reqwest::Result<Bytes>> {}

pub mod etag;
pub mod release_file;
pub mod package_index_file;
