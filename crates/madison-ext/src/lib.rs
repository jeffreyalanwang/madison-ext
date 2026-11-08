use anyhow::ensure;
use futures::future::try_join_all;
use futures::io::BufReader;
use futures::{AsyncBufReadExt as _, StreamExt as _};
use pin_cell::{PinCell, PinMut};
use reqwest::IntoUrl;
use std::io;
use std::path::PathBuf;
use std::pin::pin;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use url::Url;

use crate::transform_deb_822::parse_deb_822::Deb822Item;
use crate::transform_deb_822::parse_deb_822::parse_deb_822_lines;
use crate::transform_deb_822::process_release_file::ReleaseFileRef;
use collection_coords::{CollectionFilter, collection_info};
use package_filter::PackageFilter;
use stream_util::chunk_stream::StreamExt as _;
use stream_util::try_stream_handler::TryStreamExt as _;

mod transform_deb_822;
mod http;
mod cache;
mod consts;
mod macros;

#[cfg(feature = "serde")]
pub mod serde;

#[cfg(test)]
pub mod test_fixtures;

// Return types
pub struct Deb822Items(Vec<Deb822Item>);
pub type Error = anyhow::Error;

/// Env args that apply for the entire program execution.
/// Must be applied with [Self::apply_env].
#[derive(Debug, Clone)]
pub struct GlobalArgs {
    pub cache_dir: PathBuf,
}

impl GlobalArgs {
    /// Must be run exactly once per program execution.
    pub fn apply_env(self) {
        cache::path_rules::init_dir_var(self.cache_dir);
    }
}

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub url: String,
    pub sca: CollectionFilter,
    pub packages: PackageFilter,
}

#[cfg(feature = "suggest")]
#[derive(Debug, PartialEq)]
pub enum SuggestibleField {
    Url(String),
    Sca(collection_coords::SuggestibleField),
    Packages(package_filter::SuggestibleField),
}

pub trait Filter<T> {
    fn matches(&self, item: &T) -> bool;
}

#[cfg(feature = "suggest")]
pub trait AutocompleteFilter<T> {
    type Field;
    type Completion: IntoIterator;

    /// Checks that a candidate autocompletion does not already match other input
    /// provided within [self], and can complete [partial_input]. If it can, returns
    /// the full value for [partial_input]. Otherwise, returns empty value.
    fn autocomplete_matches(&self, candidate: T, partial_input: &Self::Field) -> Self::Completion;
}

pub mod collection_coords {
    #[cfg(feature = "suggest")]
    use super::AutocompleteFilter;
    use super::Filter;
    use crate::{consts::DIST, transform_deb_822::process_release_file::ReleaseFileRef};
    use std::{array, iter::zip};

    #[derive(Debug, Clone, Default)]
    pub struct CollectionCoords<T = String> {
        pub suite: T,
        pub component: T,
        pub architecture: T,
    }

    impl<T> CollectionCoords<T> {
        pub fn as_refs(&self) -> CollectionCoords<&'_ T> {
            CollectionCoords {
                suite: &self.suite,
                component: &self.component,
                architecture: &self.architecture,
            }
        }

        pub fn iter(&self) -> impl Iterator<Item = &'_ T> {
            self.as_refs().into_iter()
        }

        pub fn map<R>(self, map: impl Fn(T) -> R) -> CollectionCoords<R> {
            CollectionCoords {
                suite: map(self.suite),
                component: map(self.component),
                architecture: map(self.architecture),
            }
        }
    }

    impl<T> TryFrom<Vec<T>> for CollectionCoords<T> {
        type Error = Vec<T>;
        fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
            let [suite, component, architecture] = value.try_into()?;
            Ok(CollectionCoords { suite, component, architecture })
        }
    }

    impl<T> IntoIterator for CollectionCoords<T> {
        type Item = T;
        type IntoIter = array::IntoIter<T, 3>;
        fn into_iter(self) -> Self::IntoIter {
            let CollectionCoords { suite, component, architecture } = self;
            [suite, component, architecture].into_iter()
        }
    }

    /// Returns [None] if the provided ref does not point to specific
    /// collection in a structured APT repository.
    pub fn collection_info(package_index_file: &ReleaseFileRef) -> Option<CollectionCoords<&str>> {
        let mut out: CollectionCoords<_> = package_index_file.url.path_segments().unwrap()
            .filter(|s| !s.is_empty())
            .skip_while(|&path_segment| path_segment != DIST).skip(1)
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        out.architecture = out.architecture.strip_prefix("binary-").unwrap_or(out.architecture);

        Some(out)
    }

    /// A set of optional criteria that can be used to filter
    /// package index files (Packages/Sources[.gz, .xz, ...])
    /// (each of which corresponds to one "collection").
    ///
    /// Note that the default value (no filters specified) must
    /// be used for flat repositories, as they do not have any
    /// of these properties.
    pub type CollectionFilter = CollectionCoords<Vec<String>>;

    #[cfg(feature = "suggest")]
    #[derive(Debug, PartialEq)]
    pub enum SuggestibleField {
        Suite(String),
        Component(String),
        Architecture(String),
    }

    impl Filter<ReleaseFileRef> for CollectionFilter {
        fn matches(&self, package_index_file: &ReleaseFileRef) -> bool {
            let Some(actual) = collection_info(&package_index_file) else {
                return self.iter().all(|x| x.is_empty());
            };
            zip(self.iter(), actual).all(|(self_values, act)|
                self_values.is_empty() ||
                    self_values.iter().any(|self_value| self_value == act)
            )
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<ReleaseFileRef> for CollectionFilter {
        type Field = SuggestibleField;
        type Completion = Option<String>;

        fn autocomplete_matches(&self, candidate: ReleaseFileRef, partial_input: &Self::Field) -> Self::Completion {
            use SuggestibleField::*;

            let Some(candidate) = collection_info(&candidate) else { return None };
            let suite_matches_other = self.suite.iter().any(|x| x == candidate.suite);
            let component_matches_other = self.component.iter().any(|x| x == candidate.component);
            let architecture_matches_other = self.architecture.iter().any(|x| x == candidate.architecture);

            match partial_input {
                Suite(_) if suite_matches_other => None,
                Suite(partial_input) if candidate.suite.starts_with(partial_input) => Some(candidate.suite.to_owned()),
                Suite(_) => None,
                _ if !(self.suite.is_empty() || suite_matches_other) => None,

                Component(_) if component_matches_other => None,
                Component(partial_input) if candidate.component.starts_with(partial_input) => Some(candidate.component.to_owned()),
                Component(_) => None,
                _ if !(self.component.is_empty() || component_matches_other) => None,

                Architecture(_) if architecture_matches_other => None,
                Architecture(partial_input) if candidate.architecture.starts_with(partial_input) => Some(candidate.architecture.to_owned()),
                Architecture(_) => None,
            }
        }

    }

}

pub mod package_filter {
    #[cfg(feature = "suggest")]
    use super::AutocompleteFilter;
    use super::Filter;
    use crate::any;
    use crate::transform_deb_822::parse_deb_822::Deb822Entry;
    use crate::transform_deb_822::parse_deb_822::Deb822Item;
    use crate::transform_deb_822::parse_deb_822::Deb822Value;

    /// The filters that are applied within a single package index file.
    #[derive(Debug, Clone, Default)]
    pub struct PackageFilter {
        pub package_names: Vec<String>,
        pub source_and_binary: bool,
    }

    #[cfg(feature = "suggest")]
    #[derive(Debug, PartialEq)]
    pub enum SuggestibleField {
        PackageNames(String),
    }

    impl Filter<Deb822Entry> for PackageFilter {
        /// Filter using `package_names`, matching it against the `Package`
        /// field as well as, if `source_and_binary` is true, the `Source`
        /// field.
        fn matches(&self, (key, value): &Deb822Entry) -> bool {
            if
            let Deb822Value::Str(value) = value
                && any![
                    key == "Package",
                    self.source_and_binary && key == "Source",
                ]
            {
                self.package_names.is_empty()
                    || self.package_names.contains(value)
            }
            else
            {
                false
            }
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<Deb822Entry> for PackageFilter {
        type Field = SuggestibleField;
        type Completion = Option<String>;

        fn autocomplete_matches(&self, (key, candidate_value): Deb822Entry, partial_input: &Self::Field) -> Self::Completion {
            match partial_input {
                SuggestibleField::PackageNames(partial_input) => {
                    if
                    let Deb822Value::Str(candidate_value) = candidate_value
                        && any![
                            key == "Package",
                            self.source_and_binary && key == "Source",
                        ]
                        && partial_input.starts_with(partial_input)
                        && !self.package_names.iter().any(|existing_package_name|
                        partial_input.starts_with(existing_package_name)
                    )
                    {
                        Some(candidate_value)
                    }
                    else
                    {
                        None
                    }
                },
            }
        }

    }

    impl Filter<Deb822Item> for PackageFilter {
        fn matches(&self, item: &Deb822Item) -> bool {
            item.iter().any(|entry| self.matches(entry))
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<Deb822Item> for PackageFilter {
        type Field = SuggestibleField;
        type Completion = Vec<String>;

        fn autocomplete_matches(&self, candidate: Deb822Item, partial_input: &Self::Field) -> Self::Completion {
            candidate.into_iter().filter_map(|entry| self.autocomplete_matches(entry, partial_input)).collect()
        }

    }
}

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

pub async fn run(Args { url, sca, packages }: Args) -> anyhow::Result<Deb822Items> {
    use crate::cache::get_updated_package_indexes;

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

    Ok(Deb822Items(filtered_packages))
    
    // note that file descriptors are closed by drop before end of this scope
}

#[cfg(feature = "suggest")]
pub async fn suggest<const WITH_FETCH: bool>(Args { url, sca, packages }: Args, partial_input: SuggestibleField) -> anyhow::Result<Vec<String>> {
    use crate::cache::no_update;
    use SuggestibleField::*;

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
