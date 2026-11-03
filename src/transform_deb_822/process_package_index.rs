use std::future;
use futures::io::BufReader;
use futures::{AsyncBufRead, AsyncBufReadExt, AsyncRead, TryStreamExt as _};
use crate::util::lines_stream_ext::LinesStreamExt as _;

const PRESERVE_KEYS: [&str; 3] = ["Package: ", "Version: ", "Source: "];

fn should_take(line: &String) -> bool {
    PRESERVE_KEYS.iter().any(|key| line.starts_with(key))
    || line.trim().is_empty()
}

/// See [process_package_index_lines].
pub fn process_package_index(
    file: impl AsyncRead,
) -> impl AsyncRead + AsyncBufRead {
    BufReader::new(file)
        .lines()
        .try_filter_map(|line|
            future::ready(Ok(
                Some(line).filter(should_take)
            ))
        )
        .lines_reader()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unpack_data_file;
    use crate::util::test_fixtures::{file_to_async_read};
    use std::pin::pin;
    use futures::AsyncReadExt;
    use test_case::test_case;

    #[test_case("Packages")]
    #[test_case("Sources")]
    #[tokio::test]
    async fn test_len_and_contains(filename: &str) {
        unpack_data_file!(
            file, filename, file_to_async_read;
            maintainer_example: String;
            package_names: Vec<String>;
        );

        let result = process_package_index(file);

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
