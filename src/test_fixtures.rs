use futures::AsyncRead;
use metadata_gen::{detect_front_matter, extract_typed, MetadataError};
use serde_value::Value;
use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::PathBuf;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::compat::TokioAsyncReadCompatExt;

/// Read a file and/or header data from `/tests/fixtures`.
pub async fn data_file<'a>(filename: &str) -> Result<(HashMap<String, Value>, impl AsyncRead), Box<dyn std::error::Error>> {
    let file_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(filename);
    let mut file = File::open(file_path).await?;

    // Read the entire file as a single string, temporarily, so that we can call
    // extract_typed and detect_front_matter
    let mut content = String::with_capacity(
        file.metadata()
        .await
        .map(|m| usize::try_from(m.len()).unwrap_or(usize::MAX))
        .unwrap_or(0)
    );
    file.read_to_string(&mut content).await?;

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
    file.seek(SeekFrom::Start(front_matter_size)).await?;
    let _ = file.read_exact(buf).await; // fine if we didn't read all 2 chars; initialized null bytes validate correctly
    file.seek(match buf {
        [b'\n', ..   ] =>   SeekFrom::Start(front_matter_size + 1),
        [b'\r', b'\n'] =>   SeekFrom::Start(front_matter_size + 2),
        _              =>   SeekFrom::Start(front_matter_size    ),
    }).await?;

    Ok((metadata, file.compat()))
}

macro_rules! unpack_data_file {
    (
        $file_var:ident $(: $file_var_type:ty)?, $filename:expr $(, $file_convert_fn:expr)?
        $(; $key:ident $(: $type:ty)? $(, $convert_fn:expr)? )*
        $(;)?
    ) => {
        #[allow(unused)]
        let (mut metadata, file) = 
            $crate::test_fixtures::data_file($filename)
                .await.unwrap();
        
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
