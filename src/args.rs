use std::{array, iter::zip};

use url::Url;

use crate::{transform_deb_822::{parse_deb_822::{Deb822Entry, Deb822Value}, process_release_file::ReleaseFileRef}, util::{filter::Filter, macros::any}};

// #[derive(Debug, Clone)]
// struct SuggestArgs<const ALLOW_NETWORK_REQUEST: bool> {
//     url: Url,
//     suite: String,
//     component: String,
//     architecture: String,
//     package_name: String,
// }

// enum Suggestable {
//     Suite, Component, Architecture, PackageName
// }

#[derive(Debug, Clone)]
pub struct RunArgs {
    url: Url,
    sca: CollectionCoords<Option<String>>,
    packages: PackageFilter,
}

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


pub fn collection_info(package_index_file: &ReleaseFileRef) -> Option<CollectionCoords<&str>> {
    const DIST: &str = "dist";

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
pub type CollectionFilter = CollectionCoords<Option<String>>;

impl Filter<ReleaseFileRef> for CollectionFilter {
    fn matches(&self, package_index_file: &ReleaseFileRef) -> bool {
        let Some(actual) = collection_info(&package_index_file) else {
            return self.iter().all(|x| x.is_none());
        };
        zip(self.iter(), actual)
            .filter_map(|(flt, act)| flt.as_ref().map(|f| (f, act)))
            .all(|(flt, act)| flt == act)
    }
}

/// The filters that are applied within a single package index file.
#[derive(Debug, Clone)]
pub struct PackageFilter {
    pub package_names: Vec<String>, 
    pub source_and_binary: bool,
}

impl Filter<Deb822Entry> for PackageFilter {
    fn matches(&self, (key, value): &Deb822Entry) -> bool {
        if 
            let Deb822Value::Str(value) = value
            && any![
                key == "Package",
                self.source_and_binary && key == "Source",
            ]
        {
            self.package_names.contains(value)
        } 
        else 
        {
            false
        }
    }
}