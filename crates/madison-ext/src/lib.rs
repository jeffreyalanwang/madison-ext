use anyhow::ensure;
use futures::{Stream, StreamExt, TryStreamExt as _, stream};
use reqwest::IntoUrl;
use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};
use std::{sync::Arc, vec};
use url::Url;

use collection_coords::{CollectionFilter, collection_info};
use deb822_transform::release::ReleaseFileRef;
use package_filter::PackageFilter;

mod cache;
mod consts;
mod http;
mod deb822_transform;

// Return types
pub type Error = anyhow::Error;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(untagged))]
pub enum Deb822Value {
    Str(String),
    Entries(Vec<Vec<String>>),
}

impl<T> From<T> for Deb822Value 
where
    T: Into<String>,
{
    fn from(value: T) -> Self {
        Self::Str(value.into())
    }
}

pub type Deb822Entry = (String, Deb822Value);

#[derive(Debug, Clone)]
pub struct Deb822Document(Vec<Deb822Entry>);

impl Deref for Deb822Document {
    type Target = Vec<Deb822Entry>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl DerefMut for Deb822Document {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl IntoIterator for Deb822Document {
    type Item = Deb822Entry;
    type IntoIter = vec::IntoIter<Self::Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Deb822Document {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mapped = self.iter().map(|(a, b)| (a, b));
        serializer.collect_map(mapped)
    }
}

use crate::collection_coords::ToDeepOwned;
// Arguments
pub use cache::env::Env;
#[cfg(feature = "test-util")]
pub use cache::env::test_util::CacheGuard;

#[derive(Debug, Clone)]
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
    use crate::{consts::DISTS, deb822_transform::release::ReleaseFileRef};
    use super::Filter;
    use std::{array, iter::zip};

    #[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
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
            Ok(CollectionCoords {
                suite,
                component,
                architecture,
            })
        }
    }

    impl<T> IntoIterator for CollectionCoords<T> {
        type Item = T;
        type IntoIter = array::IntoIter<T, 3>;
        fn into_iter(self) -> Self::IntoIter {
            let CollectionCoords {
                suite,
                component,
                architecture,
            } = self;
            [suite, component, architecture].into_iter()
        }
    }

    /// A trait that provides a method to turn an owned
    /// type with a lifetime into one without a lifetime
    /// using its reference fields' [ToOwned::`to_owned`]
    /// methods.
    pub trait ToDeepOwned {
        type Owned;
        fn to_deep_owned(self) -> Self::Owned;
    }
    impl<T> ToDeepOwned for CollectionCoords<&T> 
    where 
        T: ToOwned + ?Sized,
    {
        type Owned = CollectionCoords<T::Owned>;
        fn to_deep_owned(self) -> Self::Owned {
            self.map(|x| x.to_owned())
        }
    }
    impl<T> ToDeepOwned for Option<T>
    where
        T: ToDeepOwned,
    {
        type Owned = Option<T::Owned>;
        fn to_deep_owned(self) -> Self::Owned {
            self.map(|x| x.to_deep_owned())
        }
    }

    /// Returns [None] if the provided ref does not point to specific
    /// collection in a structured APT repository.
    /// 
    /// # Panics
    /// If a URL is cannot-be-a-base.
    #[must_use]
    pub fn collection_info(package_index_file: &ReleaseFileRef) -> Option<CollectionCoords<&str>> {
        let vec: Vec<_> = package_index_file
            .url
                .path_segments()
                .unwrap()
            .filter(|s| !s.is_empty())
                .skip_while(|&path_segment| path_segment != DISTS)
                .skip(1)
            .take(3)
            .collect();

        let mut out: CollectionCoords<_> = vec.try_into().ok()?;
        out.architecture = out
            .architecture
            .strip_prefix("binary-")
            .unwrap_or(out.architecture);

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
            let Some(actual) = collection_info(package_index_file) else {
                return self.iter().all(Vec::is_empty);
            };
            zip(self.iter(), actual).all(|(self_values, act)| {
                self_values.is_empty() || self_values.iter().any(|self_value| self_value == act)
            })
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<ReleaseFileRef> for CollectionFilter {
        type Field = SuggestibleField;
        type Completion = Option<String>;

        fn autocomplete_matches(
            &self,
            candidate: ReleaseFileRef,
            partial_input: &Self::Field,
        ) -> Self::Completion {
            use SuggestibleField::*;

            let candidate = collection_info(&candidate)?;
            let suite_matches_other = self.suite.iter().any(|x| x == candidate.suite);
            let component_matches_other = self.component.iter().any(|x| x == candidate.component);
            let architecture_matches_other = self
                .architecture
                .iter()
                .any(|x| x == candidate.architecture);

            match partial_input {
                Suite(_) if suite_matches_other => None,
                Suite(partial_input) if candidate.suite.starts_with(partial_input) => {
                    Some(candidate.suite.to_owned())
                }
                Suite(_) => None,
                _ if !(self.suite.is_empty() || suite_matches_other) => None,

                Component(_) if component_matches_other => None,
                Component(partial_input) if candidate.component.starts_with(partial_input) => {
                    Some(candidate.component.to_owned())
                }
                Component(_) => None,
                _ if !(self.component.is_empty() || component_matches_other) => None,

                Architecture(_) if architecture_matches_other => None,
                Architecture(partial_input)
                    if candidate.architecture.starts_with(partial_input) =>
                {
                    Some(candidate.architecture.to_owned())
                }
                Architecture(_) => None,
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use macros::string_vec;
        use super::*;

        #[test]
        fn test_collection_info() {
            let candidate = ReleaseFileRef {
                hash: "203e1451a4c2e0edf3646a5da3cec2d8".to_string(),
                url: "http://127.0.0.1:45537/debian/dists/stable/main/binary-amd64/Packages.xz".parse().unwrap(),
            };

            let result = collection_info(&candidate);
            println!("{:#?}", result);

            let result = result.unwrap();
            assert_eq!(result, CollectionCoords { 
                suite: "stable", 
                component: "main", 
                architecture: "amd64",
            });      
        }
        
        #[test]
        fn test_filter_match() {
            let filter = CollectionFilter { 
                suite: string_vec!["stable"], 
                component: string_vec!["main"], 
                architecture: string_vec!["amd64"],
            };
            let candidate = ReleaseFileRef {
                hash: "203e1451a4c2e0edf3646a5da3cec2d8".to_string(),
                url: "http://127.0.0.1:45537/debian/dists/stable/main/binary-amd64/Packages.xz".parse().unwrap(),
            };

            assert!(filter.matches(&candidate));
        }
    }
}

pub mod package_filter {
    #[cfg(feature = "suggest")]
    use super::AutocompleteFilter;
    use super::Filter;
    use crate::Deb822Document;
    use crate::Deb822Entry;
    use crate::Deb822Value;
    use macros::any;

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
            if let Deb822Value::Str(value) = value
                && any![key == "Package", self.source_and_binary && key == "Source",]
            {
                self.package_names.is_empty() || self.package_names.contains(value)
            } else {
                false
            }
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<Deb822Entry> for PackageFilter {
        type Field = SuggestibleField;
        type Completion = Option<String>;

        fn autocomplete_matches(
            &self,
            (key, candidate_value): Deb822Entry,
            partial_input: &Self::Field,
        ) -> Self::Completion {
            match partial_input {
                SuggestibleField::PackageNames(partial_input) => {
                    if let Deb822Value::Str(candidate_value) = candidate_value
                        && any![key == "Package", self.source_and_binary && key == "Source",]
                        && candidate_value.starts_with(partial_input)
                        && !self.package_names.iter().any(|existing_package_name| {
                            partial_input.starts_with(existing_package_name)
                        })
                    {
                        Some(candidate_value)
                    } else {
                        None
                    }
                }
            }
        }
    }

    impl Filter<Deb822Document> for PackageFilter {
        fn matches(&self, item: &Deb822Document) -> bool {
            item.iter().any(|entry| self.matches(entry))
        }
    }

    #[cfg(feature = "suggest")]
    impl AutocompleteFilter<Deb822Document> for PackageFilter {
        type Field = SuggestibleField;
        type Completion = Vec<String>;

        fn autocomplete_matches(
            &self,
            candidate: Deb822Document,
            partial_input: &Self::Field,
        ) -> Self::Completion {
            candidate
                .into_iter()
                .filter_map(|entry| self.autocomplete_matches(entry, partial_input))
                .collect()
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

/// # Errors
/// In the case of cache, fetch, or parse error.
pub async fn run(
    env: &Env,
    Args { url, sca, packages }: Args,
) -> anyhow::Result<impl Stream<Item = anyhow::Result<Deb822Document>> + use<>> {
    use crate::cache::get_updated_package_indexes;

    let url = parse_as_base_url(url)?;

    let mut files = get_updated_package_indexes(env, url, |x| sca.matches(x)).await?;
    files.sort_by_key(|(metadata, _)| sort_key(metadata));

    let packages = Arc::new(packages);
    let filtered_packages = stream::iter(files).flat_map(move |(metadata, file)| {
        let packages = packages.clone();

        let sca = collection_info(&metadata).to_deep_owned();
        let flat_map = move |x| {
            Some(x)
            .filter(|x| packages.matches(x))
            .map(|x| deb822_transform::package_index::add_sca_entries(
                x,
                sca.as_ref().map(|x| x.as_refs())
            ))
            .map(|mut x| {
                x.shrink_to_fit();
                x
            })
        };

        log::info!("Processing file {}", metadata.hash);
        deb822_transform::package_index::read_and_filter_file(file, flat_map).map(|x| x.map_err(Into::into))
    });

    Ok(filtered_packages)

    // note that file descriptors are closed by drop before end of this scope
}

#[cfg(feature = "suggest")]
#[auto_enums::auto_enum]
pub async fn suggest<const WITH_FETCH: bool>(
    env: &Env,
    Args { url, sca, packages }: Args,
    partial_input: SuggestibleField,
) -> anyhow::Result<impl Stream<Item = anyhow::Result<String>> + use<WITH_FETCH>> {
    use crate::cache::no_update;
    use SuggestibleField::*;

    #[auto_enum(futures03::Stream)]
    let out = match partial_input {
        Url(partial_input) => {
            let suggestions = no_update::get_urls_starting_with(env, partial_input).await?;
            stream::iter(suggestions).map(anyhow::Result::Ok)
        }
        _ if url.is_empty() => stream::empty(),

        Sca(partial_input) => {
            let url = parse_as_base_url(url)?;

            let mut file_refs = no_update::get_package_index_refs::<WITH_FETCH>(env, url).await?;
            file_refs.sort_by_key(sort_key);

            let filtered: Vec<_> = file_refs
                .into_iter()
                .filter_map(|file_ref| sca.autocomplete_matches(file_ref, &partial_input))
                .collect();

            stream::iter(filtered).map(Ok)
        }

        Packages(partial_input) => {
            let url = parse_as_base_url(url)?;

            let mut files =
                no_update::get_package_indexes::<WITH_FETCH>(env, url, |x| sca.matches(x)).await?;
            files.sort_by_key(|(metadata, _)| sort_key(metadata));

            let packages = Arc::new(packages);
            let partial_input = Arc::new(partial_input);
            stream::iter(files).flat_map(move |(ReleaseFileRef { hash, .. }, file)| {
                let packages = packages.clone();
                let partial_input = partial_input.clone();
                let flat_map = move |x| packages.autocomplete_matches(x, partial_input.as_ref());

                log::info!("Processing file {}", hash);
                deb822_transform::package_index::read_and_filter_file(file, flat_map)
            })
        }
    };

    let out: BTreeSet<_> = out.take(1_000).try_collect().await?;
    let out = stream::iter(out).map(Ok);

    Ok(out)
}
