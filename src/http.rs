use std::sync::LazyLock;
use reqwest::Client;

static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(|| Client::default());

pub mod etag;
pub mod release_file;
pub mod package_index_file;
