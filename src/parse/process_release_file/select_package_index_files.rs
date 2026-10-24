use crate::parse::process_release_file::ReleaseFileRef;

const PACKAGE_INDEX_FILE_STEMS: [&str; 2] = ["Packages", "Sources"];
const SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS: [&str; 3] = [".xz", ".gz", ""];

// Filter to only {PACKAGE_INDEX_FILE_STEMS[*]}{SUPPORTED_FILE_EXTENSIONS[*]}
// (selecting the first of any available file extension).
pub fn select_package_index_files(entries: impl IntoIterator<Item = ReleaseFileRef>) -> Vec<ReleaseFileRef> {
    let entries = entries.into_iter().collect::<Vec<_>>();
    PACKAGE_INDEX_FILE_STEMS.iter().filter_map(|stem|
        SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS.iter().find_map(|extension| {
            let search_basename = format!("{}{}", stem, extension);
            entries.iter().find(|ReleaseFileRef { url, .. }| {
                let Some(actual_basename) = url.path_segments().unwrap().last() else { return false };
                actual_basename == search_basename
            })
        })
    ).map(|x| x.clone()).collect()
}