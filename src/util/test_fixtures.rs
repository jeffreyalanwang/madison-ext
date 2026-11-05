use futures::{AsyncBufReadExt, AsyncRead, Stream, StreamExt};
use futures::io::AllowStdIo;
use metadata_gen::{detect_front_matter, extract_typed, MetadataError};
use serde_value::Value;
use std::{collections::HashMap, fs::File};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::PathBuf;

/// Read a file and/or header data from `/tests/fixtures`.
pub fn data_file<'a>(filename: &str) -> Result<(HashMap<String, Value>, impl Read), Box<dyn std::error::Error>> {
    let file_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(filename);
    let mut file = File::open(file_path)?;

    // Read the entire file as a single string, temporarily, so that we can call
    // extract_typed and detect_front_matter
    let mut content = String::with_capacity(
        file.metadata()
        .map(|m| usize::try_from(m.len()).unwrap_or(usize::MAX))
        .unwrap_or(0)
    );
    file.read_to_string(&mut content)?;

    let metadata = match extract_typed(&content) {
        Ok(metadata) => metadata,
        Err(MetadataError::ExtractionError { message: _message }) => HashMap::new(), // if no metadata, empty hashmap
        Err(e) => return Err(e.into()),
    };
    let front_matter_size = detect_front_matter(&content)
        .map(|(_, _, size)| size)
        .unwrap_or(0) // if no metadata, read file from start
        .try_into()?;

    // Seek the file to the first body position (skipping the first newline)
    let buf = &mut [0u8; 2];
    file.seek(SeekFrom::Start(front_matter_size))?;
    let _ = file.read_exact(buf); // fine if we didn't read all 2 chars; initialized null bytes validate correctly
    file.seek(match buf {
        [b'\n', ..   ] =>   SeekFrom::Start(front_matter_size + 1),
        [b'\r', b'\n'] =>   SeekFrom::Start(front_matter_size + 2),
        _              =>   SeekFrom::Start(front_matter_size    ),
    })?;

    Ok((metadata, file))
}

/// Loads a fixture file from `tests/fixtures` and optionally extracts typed
/// values from its front-matter metadata.
///
/// This is intended for tests that need a file plus a few metadata fields from
/// the same fixture. The first argument binds a variable to the file contents,
/// optionally converted with a function such as `file_to_async_lines`.
///
/// Additional arguments after a semicolon bind metadata keys to their declared
/// Rust types. Each key is looked up in the fixture metadata, deserialized, and
/// then removed from the metadata map.
///
/// # Usage
///
/// ```rust
/// use crate::test_fixtures::{file_to_async_lines, unpack_data_file};
/// use reqwest::Url;
///
/// unpack_data_file!(
///     release_file_lines, "Release", file_to_async_lines;
///     source_url: Url, |url: String| url.parse().unwrap();
/// );
///
/// let _ = release_file_lines;
/// let _ = source_url;
/// ```
///
/// The file path is resolved relative to the repository's `tests/fixtures`
/// directory, and the optional conversion function is applied to the raw file
/// reader before it is bound.
macro_rules! unpack_data_file {
    (
        $file_var:ident $(: $file_var_type:ty)?, $filename:expr $(, $file_convert_fn:expr)?
        $(; $key:ident $(: $type:ty)? $(, $convert_fn:expr)? )*
        $(;)?
    ) => {
        #[allow(unused)]
        let (mut metadata, file) = 
            $crate::util::test_fixtures::data_file($filename).unwrap();
        
        let $file_var $(: $file_var_type)? = $( ($file_convert_fn) )?(file);

        $(
            let $key $(: $type)? = $( ($convert_fn) )?(   
                metadata
                .remove(stringify!($key)).unwrap()
                .deserialize_into().unwrap()
            );
        )*
    };
}
pub(crate) use unpack_data_file;

pub fn file_to_async_read(file: impl Read) -> impl AsyncRead {
    AllowStdIo::new(file)
}

pub fn file_to_lines(file: impl Read) -> Vec<String> {
    std::io::BufReader::new(file)
        .lines()
        .map(Result::unwrap)
        .collect()
}

pub fn file_to_async_lines(file: impl Read) -> impl Stream<Item = String> {
    futures::io::BufReader::new(file_to_async_read(file))
        .lines()
        .map(Result::unwrap)
}
