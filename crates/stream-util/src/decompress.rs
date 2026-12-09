use std::io::IoSliceMut;
use std::pin::Pin;
use std::task::Poll;
use async_compression::futures::bufread::{BzDecoder, GzipDecoder, XzDecoder};
use futures::{AsyncBufRead, AsyncRead};
use pin_project::pin_project;
use macros::tokens_or_default;

macro_rules! decompress_impl {
    (
        $(
            $f:ident -> $name:ident$(($handler:ident))?
        ),* $(,)?
    ) => {
        #[pin_project(project = DecompressProj)]
        pub enum Decompress<T> {
            $(
                $name(#[pin] tokens_or_default! { $( $handler<T> )? || T })
            ),*
        }

        impl<T> Decompress<T>
        where
            T: AsyncBufRead,
        {
            $(
                pub fn $f(inner: T) -> Self {
                    Self::$name(tokens_or_default! { $( $handler::new(inner) )? || inner })
                }
            )*
        }

        impl<T> AsyncRead for Decompress<T>
        where
            T: AsyncBufRead,
        {
            fn poll_read(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &mut [u8]) -> Poll<std::io::Result<usize>> {
                match self.project() {
                    $(
                        DecompressProj::$name(inner) => inner.poll_read(cx, buf)
                    ),*
                }
            }

            fn poll_read_vectored(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>, bufs: &mut [IoSliceMut<'_>]) -> Poll<std::io::Result<usize>> {
                match self.project() {
                    $(
                        DecompressProj::$name(inner) => inner.poll_read_vectored(cx, bufs)
                    ),*
                }
            }
        }
    };
}

decompress_impl!(
    xz -> Xz(XzDecoder),
    gzip -> Gzip(GzipDecoder),
    bz -> Bz(BzDecoder),
    passthrough -> Passthrough,
);
