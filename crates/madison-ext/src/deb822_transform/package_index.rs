use crate::Deb822Item;
use crate::consts::PRESERVE_KEYS;
use crate::deb822_transform::parse::collect_deb_822_lines;
use atomic_pincell::AtomicRefCell;
use futures::io::BufReader;
use futures::{AsyncBufRead, AsyncBufReadExt, AsyncRead, TryStreamExt as _};
use stream_util::chunk_stream::StreamExt as _;
use stream_util::try_stream_handler::TryStreamExt as _;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use std::{future, io};
use std::pin::pin;
use stream_util::async_files::LinesStreamExt as _;

fn should_take(line: &str) -> bool {
    PRESERVE_KEYS.iter().any(|key| line.starts_with(key))
    || line.trim().is_empty()
}

/// Filter a package index into one that.
pub fn process_package_index(
    file: impl AsyncRead,
) -> impl AsyncBufRead {
    BufReader::new(file)
        .lines()
        .try_filter_map(|line|
            future::ready(Ok(
                Some(line).filter(|x| should_take(x))
            ))
        )
        .lines_reader()
}

/// Read, parse, and filter a single package index file.
/// Returns a list of packages.
pub async fn read_and_filter_file<R, F>(file: tokio::fs::File, flat_map: F) -> io::Result<Vec<R::Item>>
where
    F: Fn(Deb822Item) -> R,
    R: IntoIterator,
{
    BufReader::new(file.compat())
    .lines()
    .try_consume(async |st| { // TODO abstract the stream-chunking logic into [chunk_stream]
        let section = st.chunk_by_delimiter(|line| line.is_empty());
        let section = pin!(AtomicRefCell::new_pinned(section));
        let mut section = section.as_ref().borrow_pin_mut();

        let mut acc = Vec::new();
        loop {
            let package = collect_deb_822_lines(section.get_pin_mut()).await;
            let mapped = flat_map(package);
            acc.extend(mapped);

            if !section.get_pin_mut().discard_section_remaining() {
                return acc
            }
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_fixtures::{data_file::file_to_async_read, unpack_data_file};
    use futures::AsyncReadExt;
    use std::pin::pin;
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
