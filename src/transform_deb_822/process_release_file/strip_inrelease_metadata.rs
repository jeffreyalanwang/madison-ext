use futures::{Stream, StreamExt};
use std::future;

/// If this is an InRelease file, extract the actual data portion.
/// Transforms a stream of lines into a stream of lines,
/// excluding the header and footer in the output.
pub fn strip_inrelease_metadata(file: impl Stream<Item = String>) -> impl Stream<Item = String> {
    const INRELEASE_MSG_HEADER: &str = "-----BEGIN PGP SIGNED MESSAGE-----";
    const INRELEASE_MSG_FOOTER: &str = "-----BEGIN PGP SIGNATURE-----";
    
    file.skip_while(|line| future::ready(line == INRELEASE_MSG_HEADER))
        .take_while(|line| future::ready(line != INRELEASE_MSG_FOOTER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::test_fixtures::{file_to_async_lines, unpack_data_file};

    #[tokio::test]
    async fn strips_gpg_data() {
        unpack_data_file!(
            inrelease_file_lines, "InRelease", file_to_async_lines;
            message_line_count: usize;
        );

        let actual_count = strip_inrelease_metadata(inrelease_file_lines)
            .inspect(|s| println!("{}", s))
            .count().await;
        assert_eq!(actual_count, message_line_count);
    }
}