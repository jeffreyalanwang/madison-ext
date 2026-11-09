use futures::TryStream;
use futures::channel::oneshot::Receiver;
use pin_project::pin_project;
use std::task::ready;
use std::{pin::Pin, task::{Context, Poll}};
use try_stream_wrapper::TryStreamWrapper;

mod try_stream_wrapper {
    use futures::channel::oneshot;
    use futures::channel::oneshot::{Receiver, Sender};
    use futures::{Stream, TryStream};
    use pin_project::pin_project;
    use std::pin::Pin;
    use std::task::{Context, Poll, ready};

    /// Wraps a TryStream `source` and returns its unwrapped values until
    /// `St` yields an error. Then, moves the error to `error_out`.
    /// As long as `error_out` is [Some], polling this stream returns
    /// [Poll::Pending].
    #[pin_project]
    pub struct TryStreamWrapper<St: TryStream> {        
        #[pin]
        source: St,
        error_out: Option<Sender<St::Error>>,
    }

    impl<St: TryStream> TryStreamWrapper<St> {
        pub(super) fn new(source: St) -> (Self, Receiver<St::Error>) {
            let (sender, receiver) = oneshot::channel();
            return (
                Self {
                    source,
                    error_out: Some(sender),
                },
                receiver,
            )
        }
    }

    impl<St: TryStream> Stream for TryStreamWrapper<St> {
        type Item = St::Ok;

        fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            let this = self.project();

            if this.error_out.is_none() {
                return Poll::Pending;
            }

            match ready!(this.source.try_poll_next(cx)) {
                Some(Err(error)) => {
                    let _ = this.error_out.take().unwrap().send(error);
                    Poll::Pending
                }
                Some(Ok(value)) => Poll::Ready(Some(value)),
                None => Poll::Ready(None),
            }
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            self.source.size_hint()
        }
    }
}

#[pin_project]
struct TryStreamHandler<Fut, E> {
    #[pin]
    future: Fut,

    #[pin]
    error_out: Receiver<E>,
}

impl<Fut: Future, E> Future for TryStreamHandler<Fut, E> {
    type Output = Result<Fut::Output, E>;
    
    fn poll(self: Pin<&mut Self>, cx: &mut Context) -> Poll<Self::Output> {
        let this = self.project();

        if let Poll::Ready(future_result) = this.future.poll(cx) {
            Poll::Ready(Ok(future_result))
        } else {
            Poll::Ready(Err(ready!(this.error_out.poll(cx)).unwrap()))
        }
    }
}

pub trait TryStreamExt<St: TryStream> {
    /// Filter this [TryStream] by unwrapping all values before passing them 
    /// to a stream-consuming async function `f`. Return a future which resolves
    /// to `Some(r)` where `r` is the return value of `f`, if it successfully
    /// collects the [TryStream]. If the [TryStream] returns any error, `f`'s
    /// future is never polled again (allowing it to be silently dropped outside
    /// the scope of this function) and the error is returned.
    fn try_consume<Fut: Future>(
        self,
        f: impl FnOnce(TryStreamWrapper<St>) -> Fut,
    ) -> impl Future<Output = Result<Fut::Output, St::Error>>;
}

impl<St: TryStream> TryStreamExt<St> for St {
    fn try_consume<Fut: Future>(
        self,
        f: impl FnOnce(TryStreamWrapper<St>) -> Fut,
    ) -> impl Future<Output = Result<Fut::Output, St::Error>> {

        let (try_stream_wrapper, error_out) = 
            TryStreamWrapper::new(self);
        
        TryStreamHandler {
            future: f(try_stream_wrapper),
            error_out,
        }
    }
}
