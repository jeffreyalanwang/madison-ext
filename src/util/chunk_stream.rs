use std::{pin::Pin, task::{Context, Poll, ready}};
use futures::{Stream, StreamExt as _};
use std::future;
use pin_project::pin_project;
use stream_wrapper::DelimitedStreamWrapper;

mod stream_wrapper {
    use std::{cmp::max, pin::Pin, task::{Context, Poll, ready}};
    use futures::Stream;
    use pin_project::pin_project;

    /// A stream view that yields items from an inner stream until a delimiter is
    /// encountered.
    ///
    /// Once a delimiter is reached, the wrapper stops yielding and marks itself
    /// as exhausted for the current window. It can then be reset by
    /// [DelimitedStreamWrapper::seek_to_next], allowing the same underlying stream
    /// to be reused for the next chunk.
    #[must_use = "streams do nothing unless polled"]
    #[pin_project]
    pub struct DelimitedStreamWrapper<St, F> {
        #[pin]
        stream: St,
        f: F,

        /// When `0`, yield as normal from inner stream.
        /// 
        /// When [None], skip -1 delimiters, i.e. yield 
        /// [Poll::Ready(None)] until the next time that
        /// [to_next_section] is called.
        skip_n_delimiters: Option<usize>,
    }

    impl<St, F> DelimitedStreamWrapper<St, F> 
    where
        St: Stream,
        F: Fn(&St::Item) -> bool,
    {
        /// Creates a wrapper around `stream` that stops at items matching the
        /// provided delimiter predicate.
        pub(super) fn new(stream: St, f: F) -> Self {
            Self {
                stream,
                f,
                skip_n_delimiters: Some(0),
            }
        }

        /// Advances the wrapper to the next section after the current delimiter.
        ///
        /// This allows a caller to discard the delimiter boundary and start
        /// reading the following chunk from the same underlying stream.
        pub(super) fn seek_to_next(self: Pin<&mut Self>) {
            let this = self.project();
            if let Some(n) = this.skip_n_delimiters {
                *n += 1;
            } else {
                this.skip_n_delimiters.insert(0);
            }
        }

        /// Returns a best-effort hint describing how many more delimiter-based
        /// terminations may still appear before the inner stream is exhausted.
        ///
        /// The lower and upper bounds are intended to help consumers estimate the
        /// number of remaining chunks without requiring an eager scan.
        pub(super) fn remaining_terminates_hint(&self) -> (usize, Option<usize>) {
            let (inner_lower, inner_upper) = self.stream.size_hint();

            let lower = match self.skip_n_delimiters {
                Some(0) | None => if inner_lower > 0 { 1 } else { 0 },
                Some(_n) => 0,
            };

            let upper = inner_upper.map(|inner_upper| {
                let upper = match self.skip_n_delimiters {
                    Some(0) | None => inner_upper + 1,
                    Some(n) => inner_upper + 1 - n,
                };
                max(upper, lower)
            });

            (lower, upper)
        }
    }

    impl<St, F> Stream for DelimitedStreamWrapper<St, F>
    where
        St: Stream,
        F: Fn(&St::Item) -> bool,
    {
        type Item = St::Item;

        fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<St::Item>> {
            let mut this = self.project();

            match this.skip_n_delimiters {
                None => return Poll::Ready(None),
                Some(n) => {
                    while *n > 0 {
                        let Some(item) = 
                            ready!(this.stream.as_mut().poll_next(cx)) 
                            else { return Poll::Ready(None) };
                        if (this.f)(&item) {
                            *n -= 1;
                        }
                    }
                }
            }

            Poll::Ready(
                match ready!(this.stream.poll_next(cx)) {
                    None => None,
                    Some(item) if (this.f)(&item) => {
                        *this.skip_n_delimiters = None;
                        None
                    },
                    Some(item) => Some(item)
                }
            )
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            if self.skip_n_delimiters.is_none() {
                return (0, Some(0));
            }

            let (_, upper) = self.stream.size_hint();
            (0, upper) // can't know a lower bound, due to the predicate
        }
    }
}

type StWrapper<'a, St, FnD> = Pin<&'a mut DelimitedStreamWrapper<St, FnD>>;

/// A stream that groups items from an inner stream into chunks based on a
/// delimiter and a mapping function.
///
/// Each chunk is produced by invoking `map` with a `DelimitedStreamWrapper`
/// containing the items for the current section. The wrapper advances once the
/// chunk has been consumed, allowing the next section to be processed in turn.
#[pin_project]
#[must_use = "streams do nothing unless polled"]
struct MapChunkStream<St, FnD, FnS, Fut> {

    #[pin]
    wrapped_stream: DelimitedStreamWrapper<St, FnD>,

    stream_consumer: FnS,

    #[pin]
    pending_future: Option<Fut>,

}

impl<St, FnD, FnS, Fut> MapChunkStream<St, FnD, FnS, Fut>
where 
    St: Stream,
    FnD: Fn(&St::Item) -> bool,
    FnS: Fn(StWrapper<St, FnD>) -> Fut,
    Fut: Future 
{
    fn new(wrapped_stream: DelimitedStreamWrapper<St, FnD>, stream_consumer: FnS) -> Self {
        Self {
            wrapped_stream,
            stream_consumer,
            pending_future: None,
        }
    }
}

impl<St, FnD, FnS, Fut> Stream for MapChunkStream<St, FnD, FnS, Fut> 
where 
    St: Stream,
    FnD: Fn(&St::Item) -> bool,
    FnS: Fn(StWrapper<St, FnD>) -> Fut,
    Fut: Future,
{
    type Item = Fut::Output;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let mut this = self.project();

        if let Some(fut) = this.pending_future.as_mut().as_pin_mut() {
            let result = ready!(fut.poll(cx));
            this.pending_future.set(None);
            this.wrapped_stream.seek_to_next();
            return Poll::Ready(Some(result));
        }

        let fut = (this.stream_consumer)(this.wrapped_stream);
        this.pending_future.set(Some(fut));
        return this.pending_future.as_pin_mut().unwrap().poll(cx).map(Some);
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.wrapped_stream.remaining_terminates_hint()
    }
}

pub struct ChunkByDelimiter<St, F>(DelimitedStreamWrapper<St, F>);

impl<St, FnD> ChunkByDelimiter<St, FnD> 
where
    St: Stream,
    FnD: Fn(&St::Item) -> bool,
{
    /// Maps each section to a value via `map`.
    ///
    /// The returned stream yields the output of `map` for each chunk in order,
    /// with the delimiter stream wrapped in [`DelimitedStreamWrapper`] to allow
    /// section-by-section inspection.
    pub fn map<FnS, Fut>(self, f: FnS) -> impl Stream<Item = Fut::Output> 
    where 
        FnS: Fn(StWrapper<St, FnD>) -> Fut,
        Fut: Future,
    {
        MapChunkStream::new(self.0, f)
    }

    pub fn filter_map<FnS, Fut, R>(self, f: FnS) -> impl Stream<Item = R>
    where 
        FnS: Fn(StWrapper<St, FnD>) -> Fut,
        Fut: Future<Output = Option<R>>,
    {
        self.map(f).filter_map(future::ready)
    }
}

pub trait StreamExt<St: Stream> {
    fn chunk_by_delimiter<F>(self, delimiter: F) -> ChunkByDelimiter<St, F> 
    where 
        F: Fn(&St::Item) -> bool;
}

impl<St: Stream> StreamExt<St> for St {
    fn chunk_by_delimiter<F>(self, delimiter: F) -> ChunkByDelimiter<St, F> 
    where 
        F: Fn(&<St as Stream>::Item) -> bool 
    {
        ChunkByDelimiter(DelimitedStreamWrapper::new(self, delimiter))
    }
}

mod temp {
    use futures::{FutureExt, Stream, StreamExt as _, future};
    use crate::{transform_deb_822::parse_deb_822::{Deb822Entry, parse_deb_822_lines}, util::chunk_stream::{ChunkByDelimiter, MapChunkStream, StWrapper, StreamExt, stream_wrapper::DelimitedStreamWrapper}};

    fn placeholder<'a, 'b>(_stream: impl Stream<Item = i64> + 'b) -> impl Future<Output = i32> + 'a {
        async { 3 }
    }

    async fn consume(stream: impl Stream<Item = i64> + 'static) {
        let b = DelimitedStreamWrapper::new(stream, |_| true);
        MapChunkStream::new(b, |_| future::ready(3));
    }
}