use crate::transform_deb_822::parse_deb_822::Deb822Item;
use crate::transform_deb_822::parse_deb_822::parse_deb_822_lines;
use crate::transform_deb_822::process_release_file::ReleaseFileRef;
use crate::types::collection_coords::collection_info;
use crate::types::{Filter, RunArgs, SuggestibleRunArgs};
use crate::util::chunk_stream::StreamExt as _;
use crate::util::try_stream_handler::TryStreamExt as _;
use anyhow::ensure;
use futures::future::try_join_all;
use futures::io::BufReader;
use futures::{AsyncBufReadExt as _, StreamExt as _};
use pin_cell::{PinCell, PinMut};
use reqwest::IntoUrl;
use std::io;
use std::pin::pin;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use url::Url;

fn parse_as_base_url(url: impl IntoUrl) -> anyhow::Result<Url> {
    let out = url.into_url()?;
    ensure!(!out.cannot_be_a_base(), "Provided url is not a base");
    Ok(out)
}

fn sort_key(package_index_ref: &ReleaseFileRef) -> impl Ord + use<> {
    collection_info(package_index_ref)
    .map(|x| x.architecture)
    .filter(|&arch| arch != "source")
    .unwrap_or_default()
    .to_string()
}

/// Read, parse, and filter a single package index file.
/// Returns a list of packages.
async fn read_and_filter_file<R, F>(file: tokio::fs::File, flat_map: F) -> io::Result<Vec<R::Item>>
where
    F: Fn(Deb822Item) -> R,
    R: IntoIterator
{
    BufReader::new(file.compat())
    .lines()
    .try_consume(async |st| { // TODO abstract the stream-chunking logic into [chunk_stream]
        let section = st.chunk_by_delimiter(|line| line.is_empty());
        let section = pin!(PinCell::new(section));
        let mut section: PinMut<_> = section.as_ref().borrow_mut();

        let mut acc = Vec::new();
        loop {
            let package = parse_deb_822_lines(PinMut::as_mut(&mut section)).collect().await;
            let mapped = flat_map(package);
            acc.extend(mapped);

            if !PinMut::as_mut(&mut section).to_next_section() {
                return acc
            }
        }
    })
    .await
}

pub async fn run(RunArgs { url, sca, packages }: RunArgs) -> anyhow::Result<Vec<Deb822Item>> {
    use crate::cache::get_updated_package_indexes;
    use crate::types::Filter as _;

    let url = parse_as_base_url(url)?;

    let mut files = get_updated_package_indexes(url, |x| sca.matches(x)).await?;
    files.sort_by_key(|(package_index, _file)| sort_key(package_index));

    let filtered_packages = try_join_all(
        files.into_iter().map(|(_file_ref, file)|
            read_and_filter_file(file, |x|
                Some(x).filter(|x| packages.matches(x))
            )
        )
    ).await?
        .into_iter()
        .flatten()
        .collect();

    Ok(filtered_packages)
    
    // note that file descriptors are closed by drop before end of this scope
}

pub async fn suggest<const WITH_FETCH: bool>(RunArgs { url, sca, packages }: RunArgs, partial_input: SuggestibleRunArgs) -> anyhow::Result<Vec<String>> {
    use crate::cache::no_update;
    use crate::types::AutocompleteFilter as _;
    use SuggestibleRunArgs::*;

    match partial_input {
        Url(partial_input) => {
            Ok(no_update::get_urls_starting_with(partial_input).await?)
        }
        _ if url.is_empty() => {
            Ok(Vec::new())
        }

        Sca(partial_input) => {
            let url = parse_as_base_url(url)?;

            let mut file_refs = no_update::get_package_index_refs::<WITH_FETCH>(url).await?;
            file_refs.sort_by_key(sort_key);

            let filtered = file_refs.into_iter()
                .filter_map(|file_ref| sca.autocomplete_matches(file_ref, &partial_input))
                .collect();

            Ok(filtered)
        }

        Packages(partial_input) => {
            let url = parse_as_base_url(url)?;

            let mut files = no_update::get_package_indexes::<WITH_FETCH>(url, |x| sca.matches(x)).await?;
            files.sort_by_key(|(package_index, _file)| sort_key(package_index));

            let package_names = try_join_all(
                files.into_iter().map(|(_file_ref, file)|
                    read_and_filter_file(file, |x|
                        packages.autocomplete_matches(x, &partial_input)
                    )
                )
            ).await?
                .into_iter()
                .flatten()
                .collect();
            
            Ok(package_names)
        }
    }
}
