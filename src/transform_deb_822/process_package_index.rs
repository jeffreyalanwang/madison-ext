use std::future;
use std::io::{Cursor, Error};

use futures::io::BufReader;
use futures::{AsyncBufReadExt, AsyncRead, AsyncBufRead, Stream, StreamExt};
use tokio_util::compat::TokioAsyncReadCompatExt;
use tokio_util::io::StreamReader;

const PACKAGE_KEY: &str = "Package: ";
const VERSION_KEY: &str = "Version: ";

/// From a package index file (Packages or Sources; non-compressed),
/// extract only the package name and version (the only data used by madison-lite).
pub fn process_package_index_lines(
    file: impl Stream<Item = String>,
) -> impl Stream<Item = String> {
    file.filter(|line: &String| future::ready(
        line.starts_with(PACKAGE_KEY)
        || line.starts_with(VERSION_KEY)
        || line.trim().is_empty()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{file_to_async_lines, file_to_async_read, unpack_data_file};
    use std::pin::pin;
    use futures::AsyncReadExt;
    use test_case::test_case;

    #[test_case("Packages")]
    #[test_case("Sources")]
    #[tokio::test]
    async fn test_len_and_contains(filename: &str) {
        unpack_data_file!(
            file, filename, file_to_async_lines;
            maintainer_example: String;
            package_names: Vec<String>;
        );

        let result = process_package_index_lines(file);

        let result_string: String = {
            let mut s = String::new();
            let _ = pin!(result)
                .read_to_string(&mut s)
                .await;
            s.trim().into()
        };

        println!("{}", result_string);

        assert_eq!(result_string.lines().count(), package_names.len() * 3 - 1); // 2 entries per package, plus newline between each 2 packages
        for package_name in package_names {
            assert!(result_string.contains(&package_name));
        }

        assert!(!result_string.contains(&maintainer_example));
    }
}
