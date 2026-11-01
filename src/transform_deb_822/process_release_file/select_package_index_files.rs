use std::collections::HashMap;

use reqwest::Url;

const PACKAGE_INDEX_FILE_STEMS: [&str; 2] = ["Packages", "Sources"];
const SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS: [&str; 4] = [".xz", ".gz", ".bz2", ""];

/// Returns a priority for the basename's extension (lower is better)
/// and the extension (including any period).
/// Returns [None] if basename did not match a possible package index file.
fn find_extension_priority(basename: &str) -> Option<(usize, &str)> {
    PACKAGE_INDEX_FILE_STEMS.iter().find_map(|stem|
        SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS.iter().enumerate().find_map(|(i, &extension)|
            if basename == format!("{}{}", stem, extension) {
                Some((i, extension))
            } else {
                None
            }
        )
    )
}

/// Returns [None] if not a possible package index file.
fn key_and_priority<'a>(url: &'a Url) -> Option<(&'a str, usize)> {
    let basename = url.path_segments()?.last()?;
    let (priority, extension) = find_extension_priority(basename)?;

    let href_without_extension = 
        if extension.is_empty() {
            url.as_str()
        } else {
            let href = url.as_str();
            let index = href.find(extension)?;
            &href[..index]
        };
    Some((href_without_extension, priority))
}

// Filter to only {PACKAGE_INDEX_FILE_STEMS[*]}{SUPPORTED_FILE_EXTENSIONS[*]}
// (selecting the first of any available file extension).
pub fn select_package_index_files<T, It, F>(entries: It, url_selector: F) -> Vec<T> 
where 
    It: IntoIterator<Item = T>,
    F: for<'a> Fn(&'a T) -> &'a Url,
{
    let mut hashmap = HashMap::<String, (usize, T)>::new(); // key: dir + stem

    for obj in entries.into_iter() {
        let Some((key, priority)) = key_and_priority(url_selector(&obj)) 
            else { continue };

        if let Some((existing_priority, _)) = hashmap.get(key) 
                && *existing_priority < priority // i.e. existing is better
        {
            continue;
        }

        hashmap.insert(key.into(), (priority, obj));
    }
    
    hashmap.into_values().map(|(_, obj)| obj).collect()
}

#[cfg(test)]
mod tests {
    use crate::test_fixtures::{file_to_lines, unpack_data_file};
    use super::*;

    #[tokio::test]
    async fn finds_and_prioritizes() {
        unpack_data_file!(
            entries: Vec<Url>, "package_index_file_urls.txt", |file| {
                file_to_lines(file)
                .iter().map(|x| x.parse().unwrap())
                .collect()
            };
        );

        let result = select_package_index_files(entries, |x| x);
        
        for x in &result { println!("{}", x.as_str()) };

        assert!(!result.is_empty());
        for item in &result {
            assert!(item.as_str().ends_with(".xz"))
        }
        assert!(
            result.iter().any(|x|
                 x.as_str().ends_with("Sources.xz")
            )
        );
    }
}