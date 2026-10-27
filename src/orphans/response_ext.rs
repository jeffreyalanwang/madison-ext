use futures::{AsyncBufReadExt as _, Stream, TryStreamExt as _, io::BufReader};
use reqwest::Response;

pub trait ResponseExt {
    fn lines(self) -> impl Stream<Item = Result<String, reqwest::Error>>;
}

impl ResponseExt for Response {
    fn lines(self) -> impl Stream<Item = Result<String, reqwest::Error>> {
        let bytes_async_read = self
            .bytes_stream()
            .map_err(std::io::Error::other)
            .into_async_read();
        BufReader::new(bytes_async_read)
            .lines()
            .map_err(|io_err| io_err.downcast().unwrap())
    }
}