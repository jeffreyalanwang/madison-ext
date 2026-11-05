use std::io;
use crate::cache::get_cached_package_indexes::get_cached_package_indexes;
use crate::util::chunk_stream::StreamExt as _;
use crate::util::try_stream_handler::TryStreamExt as _;
use anyhow::ensure;
use futures::{AsyncBufReadExt as _, StreamExt as _};
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use url::Url;
use crate::args::{Filter as _, RunArgs};
use futures::future::join_all;
use crate::transform_deb_822::parse_deb_822::parse_deb_822_lines;
use pin_cell::{PinCell, PinMut};
use std::pin::pin;
use futures::io::BufReader;
use crate::transform_deb_822::parse_deb_822::Deb822Item;
use crate::args::package_filter::PackageFilter;

/// Read, parse, and filter a single package index file using
/// `package_names`, matching it against the `Package` field
/// as well as, if `source_and_binary` is true, the `Source`
/// field.
async fn read_and_filter_file(file: tokio::fs::File, filter: &PackageFilter) -> io::Result<Vec<Deb822Item>> {
    BufReader::new(file.compat())
    .lines()
    .try_consume(async |st| { // TODO abstract the stream-chunking logic into [chunk_stream]
        let section = st.chunk_by_delimiter(|line| line.is_empty());
        let section = pin!(PinCell::new(section));
        let mut section: PinMut<_> = section.as_ref().borrow_mut();

        let mut acc = Vec::new();
        loop {
            let package: Vec<_> = parse_deb_822_lines(PinMut::as_mut(&mut section)).collect().await;
            if package.iter().any(|entry| filter.matches(entry)) {
                acc.push(package);
            }

            if !PinMut::as_mut(&mut section).to_next_section() {
                return acc
            }
        }
    })
    .await
}

/// Returns a list of packages.
async fn exec_madison(files: Vec<tokio::fs::File>, filter: &PackageFilter) -> io::Result<Vec<Deb822Item>> {

    let futures = files.into_iter().map(|file| 
        read_and_filter_file(file, filter)
    );

    let mut packages = Vec::new();
    for stream_result in join_all(futures).await {
        packages.extend(stream_result?);
    }

    Ok(packages)
}

pub async fn run(RunArgs { url, sca, packages }: RunArgs) -> anyhow::Result<Vec<Deb822Item>> {
    let url: Url = url.parse()?;
    ensure!(!url.cannot_be_a_base(), "Provided url is not a base");

    let files = get_cached_package_indexes(url, sca).await?.unwrap_or_default();
    exec_madison(files, &packages).await.map_err(Into::into)
    // note that file descriptors are dropped by end of this scope
}
