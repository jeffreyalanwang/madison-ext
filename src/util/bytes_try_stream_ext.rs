use futures::{AsyncBufRead, AsyncBufReadExt as _, Stream, TryStream, TryStreamExt as _, io::BufReader};
use tokio_util::bytes::Bytes;

pub trait BytesTryStreamExt<E> {
    fn into_boxed_buf_read(self) -> impl AsyncBufRead;
    fn lines(self) -> impl Stream<Item = Result<String, E>>;
}

impl<T, E> BytesTryStreamExt<E> for T 
where 
    E: core::error::Error + Send + Sync + 'static,
    T: TryStream<Ok = Bytes, Error = E> 
{
    fn into_boxed_buf_read(self) -> impl AsyncBufRead {
        let async_read = self
            .map_err(std::io::Error::other)
            .into_async_read();
        BufReader::new(async_read)
    }

    fn lines(self) -> impl Stream<Item = Result<String, E>> {
        self.into_boxed_buf_read()
            .lines()
            .map_err(|io_err| io_err.downcast().unwrap())
    }

}
