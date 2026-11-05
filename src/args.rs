use std::sync::LazyLock;
use std::env;
use std::path::PathBuf;
use struct_to_enum::{FieldName};
use crate::args::{collection_coords::CollectionCoords, package_filter::PackageFilter};
use crate::*; // imports internal macros for nested FieldName impls

pub static CACHE_DIR: LazyLock<PathBuf> = LazyLock::new(|| 
    env::var("CACHE_DIR").as_deref()
    .unwrap_or("/var/cache/madison-ext/")
    .to_owned()
    .into()
);

#[derive(Debug, Clone, FieldName)]
#[stem_name_derive(Debug, Clone, PartialEq)]
pub struct RunArgs {
    pub url: String,

    #[stem_name(nested)]
    pub sca: CollectionCoords<Option<String>>,

    #[stem_name(nested)]
    pub packages: PackageFilter,
}

pub trait Filter<T> {
    fn matches(&self, item: &T) -> bool;
}

pub mod collection_coords {
    use std::{array, iter::zip};
    use struct_to_enum::FieldName;
    use crate::{args::Filter, consts::DIST, transform_deb_822::process_release_file::ReleaseFileRef};

    #[derive(Debug, Clone, Default, FieldName)]
    #[stem_name_derive(Debug, Clone, PartialEq)]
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
}

pub mod package_filter {
    use struct_to_enum::FieldName;

use crate::any;
    use crate::transform_deb_822::parse_deb_822::Deb822Value;
    use crate::transform_deb_822::parse_deb_822::Deb822Entry;
    use super::Filter;

    /// The filters that are applied within a single package index file.
    #[derive(Debug, Clone, FieldName)]
    #[stem_name_derive(Debug, Clone, PartialEq)]
    pub struct PackageFilter {
        pub package_names: Vec<String>, 

        #[stem_name(skip)] // bools are not suggestable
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
}

