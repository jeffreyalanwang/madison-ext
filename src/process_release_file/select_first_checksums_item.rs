use crate::parse_deb_822::{Deb822Entry, Deb822Value};
use futures::Stream;
use std::pin::pin;
use stream_find::StreamFind;

const RELEASE_FILE_SUM_KEYS: [&str; 3] = ["MD5Sum", "SHA1", "SHA256"];

/// Select the first [Deb822Value::Entries] value from a Release file stream
/// providing file checksums of any algorithm.
pub async fn select_first_checksums_item(
    release_file: impl Stream<Item = Deb822Entry>,
) -> Option<Vec<Vec<String>>> {

    pin!(release_file)
    .find_map(async |(key, value)| {
        if RELEASE_FILE_SUM_KEYS.contains(&&*key)
            && let Deb822Value::Entries(entries) = value
        {
            Some(entries)
        } else {
            None
        }
    })
    .await

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_deb_822::{parse_deb_822, parse_deb_822_lines};
    use crate::process_release_file::{process_release_file, ReleaseFileRef};
    use crate::process_release_file::select_first_checksums_item::select_first_checksums_item;
    use crate::test_fixtures::data_file;
    use futures::AsyncBufReadExt;
    use futures::io::BufReader;
    use reqwest::Url;
    use serde_value::Value;
    use futures::StreamExt;
    use crate::process_release_file::strip_inrelease_metadata::strip_inrelease_metadata;
    use crate::process_release_file::strip_release_file_basename::strip_release_file_basename;

    #[tokio::test]
    async fn finds_first_value() {
        let (metadata, release_file) = data_file("Release").await.unwrap();
        let first_sum_type_len: usize = metadata["first_sum_type_len"].clone().deserialize_into().unwrap();

        let document = parse_deb_822(release_file);

        let result = select_first_checksums_item(document)
            .await
            .unwrap(); // empty vector if we couldn't find

        println!("{:#?}", result);
        assert!(!result.is_empty());
        for entry in result {
            assert_eq!(entry.len(), 3);
            assert_eq!(entry[0].len(), first_sum_type_len);
        }
    }
}