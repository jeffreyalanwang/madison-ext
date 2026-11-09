use futures::AsyncBufRead;
use futures::AsyncRead;
use futures::Stream;
use futures::TryStream;
use futures::{AsyncBufReadExt as _, TryStreamExt as _, io::BufReader};
use pin_project::pin_project;
use std::io;
use std::io::Cursor;
use std::task::Poll;
use futures::stream::{IntoAsyncRead, MapErr};
use tokio_util::bytes::Bytes;
use tokio_util::compat::TokioAsyncReadCompatExt as _;
use tokio_util::io::StreamReader;

#[pin_project]
pub struct LinesAsBytes<St> {
    next_yield_newline: bool,
    #[pin]
    inner: St,
}

impl<St: TryStream<Ok = String>> LinesAsBytes<St> {
    pub fn new(try_stream: St) -> Self {
        Self {
            next_yield_newline: false,
            inner: try_stream,
        }
    }
}

impl<St: TryStream<Ok = String>> Stream for LinesAsBytes<St> {
    type Item = Result<Cursor<String>, St::Error>;

    fn poll_next(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        let this = self.project();

        if *this.next_yield_newline {
            *this.next_yield_newline = false;
            return Poll::Ready(Some(Ok(Cursor::new("\n".to_string()))));
        } else {
            *this.next_yield_newline = true;
            return this.inner.try_poll_next(cx).map_ok(Cursor::new);
        }

    }
}

pub trait LinesStreamExt {
    fn lines_reader(self) -> impl AsyncRead + AsyncBufRead;
}

impl<T: TryStream<Ok = String, Error = io::Error>> LinesStreamExt for T {
    fn lines_reader(self) -> impl AsyncRead + AsyncBufRead {
        StreamReader::new(
            LinesAsBytes::new(self)
        ).compat()
    }
}

pub trait BytesTryStreamExt<St, E>
where
    St: TryStream<Ok = Bytes, Error = E>,
{
    fn into_boxed_buf_read(self) -> BufReader<IntoAsyncRead<MapErr<St, fn(E) -> io::Error>>>;
    fn lines(self) -> impl Stream<Item = Result<String, E>>;
}

impl<St, E> BytesTryStreamExt<St, E> for St
where
    St: TryStream<Ok = Bytes, Error = E>,
    E: core::error::Error + Send + Sync + 'static,
{
    fn into_boxed_buf_read(self) -> BufReader<IntoAsyncRead<MapErr<St, fn(E) -> io::Error>>> {
        let f: fn(E) -> io::Error = io::Error::other;
        let async_read = self
            .map_err(f)
            .into_async_read();
        BufReader::new(async_read)
    }

    fn lines(self) -> impl Stream<Item = Result<String, E>> {
        self.into_boxed_buf_read()
            .lines()
            .map_err(|io_err| io_err.downcast().unwrap())
    }

}