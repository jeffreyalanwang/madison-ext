use crate::collection_coords::CollectionCoords;
use crate::consts::PRESERVE_KEYS;
use crate::{Deb822Document, Deb822Value, deb822_transform};
use atomic_pincell::AtomicRefCell;
use futures::io::BufReader;
use futures::{AsyncBufRead, AsyncBufReadExt, AsyncRead, TryStreamExt as _};
use std::pin::pin;
use std::{future, io};
use stream_util::async_files::LinesStreamExt as _;
use stream_util::chunk_stream::StreamExt as _;
use stream_util::try_stream_handler::TryStreamExt as _;

fn should_take(line: &str) -> bool {
    PRESERVE_KEYS.iter().any(|key| line.starts_with(key))
    || line.trim().is_empty()
}

/// Filter a package index into one that only contains the required data.
pub fn minify(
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
pub async fn read_and_filter_file<R, F>(file: impl AsyncRead, flat_map: F) -> io::Result<Vec<R::Item>>
where
    F: Fn(Deb822Document) -> R,
    R: IntoIterator,
{
    BufReader::new(file)
    .lines()
    .try_consume(async |st| { // TODO abstract the stream-chunking logic into [chunk_stream]
        let section = st.chunk_by_delimiter(std::string::String::is_empty);
        let section = pin!(AtomicRefCell::new_pinned(section));
        let mut section = section.as_ref().borrow_pin_mut();

        let mut acc = Vec::new();
        loop {
            let package = deb822_transform::parse::collect_from_lines(section.get_pin_mut()).await;
            let mapped = flat_map(package);
            acc.extend(mapped);

            if !section.get_pin_mut().discard_section_remaining() {
                return acc
            }
        }
    })
    .await
}

/// Does not modify if no collection coords are provided
/// (i.e. not a structured repository, thus no sca values available).
///
/// Does not add architecture, as this is already provided in
/// the package index file (see `deb822_transform::package_index`).
pub fn add_sca_entries<T>(mut to: Deb822Document, sca: Option<CollectionCoords<T>>) -> Deb822Document
where
    T: Into<String> + Into<Deb822Value>,
{
    if let Some(sca) = sca {
        let CollectionCoords { suite, component, .. } = sca;

        // Add component before suite, as architecture comes before the rest,
        // and this way we preserve some sort of order there
        to.0.push(("Component".to_owned(), component.into()));
        to.0.push(("Suite".to_owned(), suite.into()));
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::AsyncReadExt;
    use std::pin::pin;
    use test_case::test_case;
    use test_fixtures::{data_file::file_to_async_read, unpack_data_file};

    #[test_case("Packages")]
    #[test_case("Sources")]
    #[test_log::test]
    #[tokio::test]
    async fn test_len_and_contains(filename: &str) {
        unpack_data_file!(
            file, filename, file_to_async_read;
            maintainer_example: String;
            package_names: Vec<String>;
        );

        let result = minify(file);

        let result_string: String = {
            let mut s = String::new();
            let _ = pin!(result)
                .read_to_string(&mut s)
                .await;
            s.trim().into()
        };

        log::info!("{result_string}");

        for package_name in package_names {
            assert!(result_string.contains(&package_name));
        }

        assert!(!result_string.contains(&maintainer_example));
    }
}
