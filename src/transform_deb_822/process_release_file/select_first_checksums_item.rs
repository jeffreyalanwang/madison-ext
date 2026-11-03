use futures::Stream;
use std::pin::pin;
use stream_find::StreamFind;
use crate::transform_deb_822::parse_deb_822::{Deb822Entry, Deb822Value};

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
    use crate::{transform_deb_822::parse_deb_822::parse_deb_822_lines, unpack_data_file, util::test_fixtures::file_to_async_lines};
    use super::*;

    #[tokio::test]
    async fn finds_first_value() {
        unpack_data_file!(
            document, "Release", |file| parse_deb_822_lines(file_to_async_lines(file));
            first_sum_type_len: usize;
        );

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