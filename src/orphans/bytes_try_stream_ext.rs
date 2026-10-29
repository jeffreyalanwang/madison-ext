use futures::{AsyncBufReadExt as _, Stream, TryStream, TryStreamExt as _, io::BufReader};
use tokio_util::bytes::Bytes;

pub trait BytesTryStreamExt<E> {
    fn lines(self) -> impl Stream<Item = Result<String, E>>;
}

impl<T, E> BytesTryStreamExt<E> for T 
where 
    E: core::error::Error + Send + Sync + 'static,
    T: TryStream<Ok = Bytes, Error = E> 
{

    fn lines(self) -> impl Stream<Item = Result<String, E>> {
        let bytes_async_read = self
            .map_err(std::io::Error::other)
            .into_async_read();

        BufReader::new(bytes_async_read)
            .lines()
            .map_err(|io_err| io_err.downcast().unwrap())
    }

}
