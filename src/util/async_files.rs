use tokio_util::compat::TokioAsyncReadCompatExt as _;
use tokio_util::io::StreamReader;
use futures::AsyncBufRead;
use futures::AsyncRead;
use std::io;
use std::task::Poll;
use std::io::Cursor;
use futures::Stream;
use futures::TryStream;
use pin_project::pin_project;
use futures::{AsyncBufReadExt as _, TryStreamExt as _, io::BufReader};
use tokio_util::bytes::Bytes;

#[pin_project]
pub struct LinesAsBytes<St> {
    next_yield_newline: bool,
    #[pin]
    inner: St,
}

impl<St: futures::TryStream<Ok = String>> LinesAsBytes<St> {
    pub fn new(try_stream: St) -> Self {
        Self {
            next_yield_newline: false,
            inner: try_stream,
        }
    }
}

impl<St: futures::TryStream<Ok = String>> Stream for LinesAsBytes<St> {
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