use crate::transform_deb_822::process_release_file::ReleaseFileRef;

#[derive(Debug, Clone, Default)]
pub struct CollectionCoords<T = String> {
    pub suite: T,
    pub component: T,
    pub architecture: T,
}

impl<T> CollectionCoords<T> {
    pub(crate) fn map<R>(self, map: impl Fn(T) -> R) -> CollectionCoords<R> {
        CollectionCoords {
            suite: map(self.suite),
            component: map(self.component),
            architecture: map(self.architecture),
        }
    }
}

impl<T> From<[T; 3]> for CollectionCoords<T> {
    fn from(value: [T; 3]) -> Self {
        let [suite, component, architecture] = value;
        CollectionCoords { suite, component, architecture }
    }
}

impl<T> IntoIterator for CollectionCoords<T> {
    type Item = T;
    type IntoIter = core::array::IntoIter<T, 3>;
    fn into_iter(self) -> Self::IntoIter {
        [self.suite, self.component, self.architecture].into_iter()
    }    
}

pub(crate) const DIST: &str = "dist";

pub fn collection_info(package_index_file: &ReleaseFileRef) -> Option<CollectionCoords<&str>> {
    let arr: [&str; 3] = package_index_file.url.path_segments().unwrap()
        .filter(|s| !s.is_empty())
        .skip_while(|&path_segment| path_segment != DIST).skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .ok()?;
    Some(arr.into())
}

/// A set of optional criteria that can be used to filter
/// package index files (Packages/Sources[.gz, .xz, ...])
/// (each of which corresponds to one "collection").
/// 
/// Note that the default value (no filters specified) must
/// be used for flat repositories, as they do not have any 
/// of these properties.
pub trait CollectionFilter {
    fn matches(self, package_index_file: &ReleaseFileRef) -> bool;
}

impl CollectionFilter for CollectionCoords<Option<String>> {
    fn matches(self, package_index_file: &ReleaseFileRef) -> bool {
        let Some(actual) = collection_info(&package_index_file) else {
            return self.into_iter().all(|x| x.is_none());
        };
        zip(self, actual)
            .filter_map(|(flt, act)| flt.map(|f| (f, act)))
            .all(|(flt, act)| flt == act)
    }
}