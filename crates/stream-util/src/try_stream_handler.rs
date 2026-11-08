use std::{cell::RefCell, pin::Pin, rc::Rc, task::{Context, Poll}};

use futures::TryStream;
use pin_project::pin_project;
use try_stream_wrapper::TryStreamWrapper;

mod try_stream_wrapper {
    use futures::{Stream, TryStream};
    use pin_project::pin_project;
    use std::cell::RefCell;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::task::{Context, Poll, ready};

    /// Wraps a TryStream `source` and returns its unwrapped values until
    /// `St` yields an error. Then, moves the error to `error_out`.
    /// As long as `error_out` is [Some], polling this stream returns
    /// [Poll::Pending].
    #[pin_project]
    pub struct TryStreamWrapper<St: TryStream> {        
        #[pin]
        source: St,
        error_out: Rc<RefCell<Option<St::Error>>>,
    }

    impl<St: TryStream> TryStreamWrapper<St> {
        pub(super) fn new(source: St) -> (Self, Rc<RefCell<Option<St::Error>>>) {
            let error_out = Rc::new(RefCell::new(None));
            return (
                Self {
                    source,
                    error_out: error_out.clone(),
                },
                error_out,
            )
        }
    }

    impl<St: TryStream> Stream for TryStreamWrapper<St> {
        type Item = St::Ok;
        
        fn size_hint(&self) -> (usize, Option<usize>) {
            self.source.size_hint()
        }

        fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            let this = self.project();

            if this.error_out.borrow().is_some() {
                return Poll::Pending;
            }

            match ready!(this.source.try_poll_next(cx)) {
                Some(Err(error)) => {
                    this.error_out.replace(Some(error));
                    Poll::Pending
                }
                Some(Ok(value)) => Poll::Ready(Some(value)),
                None => Poll::Ready(None),
            }
        }
    }
}

#[pin_project]
struct TryStreamHandler<Fut, E> {
    #[pin]
    future: Fut,
    error_out: Rc<RefCell<Option<E>>>,
}

impl<Fut: Future, E> Future for TryStreamHandler<Fut, E> {
    type Output = Result<Fut::Output, E>;
    
    fn poll(self: Pin<&mut Self>, cx: &mut Context) -> Poll<Self::Output> {
        let this = self.project();

        match this.future.poll(cx) {
            Poll::Ready(future_result) => {
                Poll::Ready(Ok(future_result))
            }
            
            // We clear `error_out`, so caution: re-polling this
            // [TryStreamHandler] after it returns an error might
            // cause its inner future to re-poll the original stream.
            Poll::Pending 
                if let Some(error) = this.error_out.take() 
            => {
                Poll::Ready(Err(error))
            }

            Poll::Pending => {
                Poll::Pending
            }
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
