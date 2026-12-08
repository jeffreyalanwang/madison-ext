use crate::ready_and_next;
use futures::{Stream, TryStream};
use pin_project::pin_project;
use std::pin::Pin;
use std::task::{Context, Poll};

#[pin_project]
pub struct FlattenIterResults<St, It> {
    #[pin]
    inner: St,
    curr: Option<It>,
}

impl<St, I, E> Stream for FlattenIterResults<St, I::IntoIter>
where
    St: TryStream<Ok = I, Error = E>,
    I: IntoIterator,
{
    type Item = Result<I::Item, E>;
    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let mut this = self.project();

        loop {
            if let Some(it) = &mut this.curr &&
                let Some(item) = it.next()
            {
                return Poll::Ready(Some(Ok(item)));
            }
            *this.curr = None;

            match ready_and_next!(this.inner.as_mut().try_poll_next(cx)) {
                Ok(i) => {
                    *this.curr = Some(i.into_iter());
                }
                Err(error) => {
                    return Poll::Ready(Some(Err(error)));
                }
            }
        }
    }
}

pub trait StreamExt<I, T, E>: Stream<Item = Result<I, E>> + Sized
where
    I: IntoIterator<Item = T>,
{
    /// For a stream whose results have iterable `Ok` values,
    /// returns a stream that flattens the `Ok` values into
    /// multiple results. `Err` items are kept as a single
    /// `Err` item.
    fn flatten_iter_results(self) -> FlattenIterResults<Self, I::IntoIter> {
        FlattenIterResults {
            inner: self,
            curr: None,
        }
    }
}

impl<St, I, T, E> StreamExt<I, T, E> for St
where
    St: Stream<Item = Result<I, E>>,
    I: IntoIterator<Item = T>,
{}