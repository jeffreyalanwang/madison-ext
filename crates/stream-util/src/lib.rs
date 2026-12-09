pub mod try_stream_handler;
pub mod async_files;
pub mod chunk_stream;
pub mod flatten_results;
pub mod decompress;

/// Like [ready] but also propagates return of [`Option::None`].
/// In other words, causes this stream to immediately terminate
/// if the inner stream terminates.
#[macro_export]
macro_rules! ready_and_next {
    ($e:expr) => {
        match $e {
            Poll::Ready(option) => match option {
                Option::Some(v) => v,
                Option::None => {
                    return Poll::Ready(Option::None)
                },
            },
            Poll::Pending => {
                return Poll::Pending;
            }
        }
    }
}
