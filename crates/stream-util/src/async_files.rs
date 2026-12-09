use futures::Stream;
use futures::TryStream;
use futures::stream::{IntoAsyncRead, MapErr};
use futures::{AsyncBufReadExt as _, TryStreamExt as _, io::BufReader};
use pin_project::pin_project;
use std::io;
use std::io::Cursor;
use std::task::Poll;
use tokio_util::bytes::Bytes;
use tokio_util::compat::{Compat, TokioAsyncReadCompatExt as _};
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

    fn poll_next(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.project();

        if *this.next_yield_newline {
            *this.next_yield_newline = false;
            Poll::Ready(Some(Ok(Cursor::new("\n".to_string()))))
        } else {
            *this.next_yield_newline = true;
            this.inner.try_poll_next(cx).map_ok(Cursor::new)
        }

    }
}

type LinesReader<St> = Compat<StreamReader<LinesAsBytes<St>, Cursor<String>>>;
pub trait LinesStreamExt: TryStream<Ok = String, Error = io::Error> + Sized {
    #[inline]
    fn lines_reader(self) -> LinesReader<Self> {
        StreamReader::new(
            LinesAsBytes::new(self)
        ).compat()
    }
}
impl<T: TryStream<Ok = String, Error = io::Error>> LinesStreamExt for T {}

type BufReadWrapper<St, E> = BufReader<IntoAsyncRead<MapErr<St, fn(E) -> io::Error>>>;
pub trait BytesTryStreamExt<E>: TryStream<Ok = Bytes, Error = E> + Sized
where
    E: core::error::Error + Send + Sync + 'static,
{
    fn into_boxed_buf_read(self) -> BufReadWrapper<Self, E> {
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
impl<St, E> BytesTryStreamExt<E> for St
where
    St: TryStream<Ok = Bytes, Error = E>,
    E: core::error::Error + Send + Sync + 'static,
{}