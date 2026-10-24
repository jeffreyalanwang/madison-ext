use futures::{Stream, StreamExt};
use std::future;

const INRELEASE_MSG_HEADER: &str = "-----BEGIN PGP SIGNED MESSAGE-----";
const INRELEASE_MSG_FOOTER: &str = "-----BEGIN PGP SIGNATURE-----";

/// If this is an InRelease file, extract the actual data portion.
/// Transforms a stream of lines into a stream of lines,
/// excluding the header and footer in the output.
pub fn strip_inrelease_metadata(file: impl Stream<Item = String>) -> impl Stream<Item = String> {
    file.skip_while(|line| future::ready(line == INRELEASE_MSG_HEADER))
        .take_while(|line| future::ready(line != INRELEASE_MSG_FOOTER))
}

mod tests {
    use super::*;
    use crate::test_fixtures::data_file;
    use futures::io::{AsyncBufReadExt, BufReader};

    #[tokio::test]
    async fn strips_gpg_data() {
        let (metadata, inrelease_file) = data_file("InRelease").await.unwrap();
        let expected_message_line_count: usize = metadata["message_line_count"].clone().deserialize_into().unwrap();
        let inrelease_file_lines = BufReader::new(inrelease_file).lines().filter_map(async |x| x.ok());

        let actual_count = strip_inrelease_metadata(inrelease_file_lines)
            .inspect(|s| println!("{}", s))
            .count().await;
        assert_eq!(actual_count, expected_message_line_count);
    }
}