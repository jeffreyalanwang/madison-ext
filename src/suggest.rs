use anyhow::ensure;
use url::Url;

use crate::args::RunArgsFieldName::{self, *};
use crate::args::RunArgs;
use crate::cache::query::{get_package_indexes, get_urls_starting_with};

pub async fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(RunArgs { url, sca, packages }: RunArgs, suggest: RunArgsFieldName) -> anyhow::Result<Vec<String>> {

    let url = if suggest == Url {
        return get_urls_starting_with(url).await.map_err(Into::into);
    } else if url.is_empty() {
        return Ok(Vec::new())
    } else {
        let parsed: Url = url.parse()?;
        ensure!(!parsed.cannot_be_a_base(), "Provided url is not a base");
        parsed
    };

    let files = if ALLOW_NETWORK_REQUESTS {
        get_package_indexes(url, sca).await?
    };

    exec_madison(files, &packages).await.map_err(Into::into)

}
