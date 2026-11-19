//! Utilities for fuzzy-resolving URLs, fetching data, and decompressing it.

use futures::Stream;
use reqwest::Client;
use std::sync::LazyLock;
use tokio_util::bytes::Bytes;

const STREAM_MAX_CONCURRENT: usize = 5;

#[cfg(not(test))]
static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(Client::default);

/// As a `const` LazyLock, this is actually re-initialized in each usage,
/// so that [tokio::test] instances do not share a client (which would die
/// after the first test completes).
#[cfg(test)]
const HTTP_CLIENT: LazyLock<Client> = LazyLock::new(Client::default);

pub trait ReqwestByteStream: Stream<Item = reqwest::Result<Bytes>> {}
impl<T> ReqwestByteStream for T where T: Stream<Item = reqwest::Result<Bytes>> {}

pub mod walk_remote;
pub mod release_file;
pub mod repository;
pub mod package_index_file;
