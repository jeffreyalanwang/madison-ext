use std::io;
use futures::future::join_all;
use futures::{StreamExt, io::BufReader};
use futures::{AsyncBufReadExt as _, Stream};
use tokio_util::compat::TokioAsyncReadCompatExt;
use crate::args::{PackageFilter, RunArgs};
use crate::transform_deb_822::parse_deb_822::Deb822Entry;
use crate::util::chunk_stream::StreamExt as _;
use crate::util::filter::Filter as _;
use crate::{cache::get_cached_package_indexes::get_cached_package_indexes, transform_deb_822::parse_deb_822::parse_deb_822_lines, util::{collection_coords::{CollectionCoords, CollectionFilter}, try_stream_handler::TryStreamExt as _}};

mod transform_deb_822;
mod util;
mod http;
mod cache;
mod args;

fn main() {
    println!("Hello, world!");
}

// fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(_args: SuggestArgs<ALLOW_NETWORK_REQUESTS>, _suggest: Suggestable) {
    
// }

// async fn run(RunArgs { url, sca, packages }: RunArgs) -> String {
//     let files = get_cached_package_indexes(url, sca).await?;
//     exec_madison(files, packages).await?
//     // note that file descriptors are dropped by end of this scope
// }

async fn read_and_filter_package(lines: impl Stream<Item = String>, filter: &PackageFilter) -> Option<Vec<Deb822Entry>> {
    let package: Vec<_> = parse_deb_822_lines(lines).collect().await;
    return package
        .iter()
        .any(|entry| filter.matches(entry))
        .then_some(package)
}

async fn placeholder(lines: impl Stream<Item = String>) -> Option<Vec<Deb822Entry>> {
    let package: Vec<_> = parse_deb_822_lines(lines).collect().await;
    Some(package)
}

async fn consume(lines: impl Stream<Item = String>) -> Vec<Vec<Deb822Entry>> {
    let a = lines;
    let b = a.chunk_by_delimiter(|line| line.is_empty());
    let c = b.filter_map(placeholder);
    let d = c.collect();
    d.await
}

/// Read, parse, and filter a single package index file using
/// `package_names`, matching it against the `Package` field
/// as well as, if `source_and_binary` is true, the `Source`
/// field.
async fn read_and_filter_file(file: tokio::fs::File, filter: &PackageFilter) -> io::Result<Vec<Vec<Deb822Entry>>> {
    BufReader::new(file.compat())
    .lines()
    .try_consume(consume)
    .await
}

// async fn exec_madison(files: Vec<tokio::fs::File>, filter: PackageFilter) -> (String, Option<Error>) {

//     let futures = files.into_iter().map(|file| 
//         read_and_filter_file(file, &filter)
//     );

//     let x = join_all(futures).await;

//     Ok(())

// }
