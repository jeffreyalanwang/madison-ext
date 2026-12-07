use futures::{stream, Stream, StreamExt as _, FutureExt};
use pin_project::pin_project;
use std::{
    num::NonZeroUsize,
    pin::Pin,
    task::{Context, Poll, ready},
};
use std::pin::pin;
use async_stream::stream;

#[derive(Default, Copy, Clone, Debug, PartialEq)]
enum State {
    /// The delimiter has been hit in the middle of yielding for the caller.
    /// This allows us to cancel out exactly one user request to seek past
    /// the next delimiter.
    HitDelimiter,

    /// Read from the current chunk of our stream.
    #[default]
    YieldCurrent,

    /// User has requested that we skip this many
    /// delimiters before beginning to yield again.
    SkipNDelimiters(NonZeroUsize),

    /// Our inner stream has returned [None].
    InnerExhausted,
}

impl State {
    fn after_hitting_delimiter(self) -> Self {
        match self {
            Self::HitDelimiter => {
                panic!("Delimiter hit multiple times without request to skip to next")
            }
            Self::YieldCurrent => Self::HitDelimiter,
            Self::SkipNDelimiters(n) => NonZeroUsize::new(n.get() - 1)
                .map(Self::SkipNDelimiters)
                .unwrap_or(Self::YieldCurrent),
            Self::InnerExhausted => panic!("Inner stream already exhausted"),
        }
    }

    fn after_requesting_delimiter(self) -> Self {
        match self {
            Self::HitDelimiter => Self::YieldCurrent,
            Self::YieldCurrent => Self::SkipNDelimiters(NonZeroUsize::new(1).unwrap()),
            Self::SkipNDelimiters(n) => Self::SkipNDelimiters(n.saturating_add(1)),
            Self::InnerExhausted => panic!("Inner stream already exhausted"),
        }
    }
}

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
    inner: St,
    f: F,
    state: State,
}

impl<St, F> DelimitedStreamWrapper<St, F>
where
    St: Stream,
    F: Fn(&St::Item) -> bool,
{
    /// Creates a wrapper around `stream` that stops at items matching the
    /// provided delimiter predicate.
    fn new(inner: St, f: F) -> Self {
        Self {
            inner,
            f,
            state: State::default(),
        }
    }

    /// Skips the rest of the current section.
    ///
    /// This allows a caller to discard the delimiter boundary and start
    /// reading the following chunk from the same underlying stream.
    ///
    /// Returns [true] as long as the inner stream is not exhausted.
    fn discard_section_remaining(self: Pin<&mut Self>) -> bool {
        let this = self.project();
        let can_continue = *this.state != State::InnerExhausted;
        if can_continue {
            *this.state = this.state.after_requesting_delimiter();
        }
        can_continue
    }

    // /// Returns a best-effort hint describing how many more delimiter-based
    // /// terminations may still appear before the inner stream is exhausted
    // /// (including the end of the stream, whether it ends in a delimiter or not).
    // ///
    // /// The lower and upper bounds are intended to help consumers estimate the
    // /// number of remaining chunks without requiring an eager scan.
    // fn remaining_terminations_hint(&self) -> (usize, Option<usize>) {
    //     let (inner_lower, inner_upper) = self.inner.size_hint();
    //     match self.state {
    //         State::HitDelimiter | State::YieldCurrent => {
    //             let lower = inner_lower.clamp(0, 1);
    //             let upper = inner_upper.map(|inner_upper| inner_upper.saturating_add(1));
    //             (lower, upper)
    //         }
    //         State::SkipNDelimiters(n) => {
    //             let upper = inner_upper.map(|inner_upper| inner_upper.saturating_sub(n.get() - 1));
    //             (0, upper)
    //         }
    //         State::InnerExhausted => (0, Some(0)),
    //     }
    // }
}

impl<St, F> Stream for DelimitedStreamWrapper<St, F>
where
    St: Stream,
    F: Fn(&St::Item) -> bool,
{
    type Item = St::Item;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<St::Item>> {
        let mut this = self.project();
        loop {
            match this.state {
                State::InnerExhausted | State::HitDelimiter => return Poll::Ready(None),
                State::YieldCurrent | State::SkipNDelimiters(_) => {
                    // pass
                }
            }

            match ready!(this.inner.as_mut().poll_next(cx)) {
                None => {
                    *this.state = State::InnerExhausted;
                }
                Some(item) if (this.f)(&item) => {
                    *this.state = this.state.after_hitting_delimiter();
                }
                Some(non_delimiter_item) => {
                    if *this.state == State::YieldCurrent {
                        return Poll::Ready(Some(non_delimiter_item));
                    }
                    // else, SkipNDelimiters(_) => pass
                }
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self.state {
            State::HitDelimiter | State::InnerExhausted => (0, Some(0)),
            State::YieldCurrent | State::SkipNDelimiters(_) => {
                let (_, upper) = self.inner.size_hint();
                (0, upper) // can't know a lower bound, due to the predicate
            }
        }
    }
}

pub struct ChunkByDelimiter<St, F> {
    inner: St,
    delimiter: F,
}

impl<St, F> ChunkByDelimiter<St, F>
where
    St: Stream,
    F: Fn(&St::Item) -> bool,
{
    fn into_delimited_stream_wrapper(self) -> DelimitedStreamWrapper<St, F> {
        let Self { inner, delimiter } = self;
        DelimitedStreamWrapper::new(inner, delimiter)
    }

    pub fn map<FMap, R>(self, mut map: FMap) -> impl Stream<Item = R>
    where
        FMap: AsyncFnMut(Pin<&mut DelimitedStreamWrapper<St, F>>) -> R,
    {
        let this = self.into_delimited_stream_wrapper();
        stream! {
            let mut this = pin!(this);
            loop {
                yield map(this.as_mut()).await;
                if !this.as_mut().discard_section_remaining() {
                    return;
                }
            }
        }
    }

    pub fn flat_map<FMap, I>(self, flat_map: FMap) -> impl Stream<Item = I::Item>
    where
        FMap: AsyncFnMut(Pin<&mut DelimitedStreamWrapper<St, F>>) -> I,
        I: IntoIterator,
    {
        self.map(flat_map).map(stream::iter).flatten()
    }
}

pub trait StreamExt: Stream + Sized {
    fn chunk_by_delimiter<F>(self, delimiter: F) -> ChunkByDelimiter<Self, F>
    where
        F: Fn(&Self::Item) -> bool,
    {
        ChunkByDelimiter { inner: self, delimiter }
    }
}

impl<St: Stream> StreamExt for St {}
