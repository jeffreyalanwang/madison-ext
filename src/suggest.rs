use anyhow::ensure;
use url::Url;

use crate::args::RunArgsFieldName;
use crate::args::RunArgs;

pub fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(RunArgs { url, sca, packages }: RunArgs, suggest: RunArgsFieldName) -> anyhow::Result<String> {
    let url: Url = url.parse()?;
    ensure!(!url.cannot_be_a_base(), "Provided url is not a base");

    let files = get_cached_package_indexes(url, sca).await?.unwrap_or_default();
    exec_madison(files, &packages).await.map_err(Into::into)
}
