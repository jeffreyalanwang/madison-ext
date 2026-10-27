use futures::TryStream;
use try_stream_wrapper::TryStreamWrapper;

mod try_stream_wrapper {
    use std::pin::Pin;
    use std::task::{Context, Poll, ready};
    use futures::{Stream, TryStream};
    use pin_project::pin_project;

    #[pin_project]
    pub struct TryStreamWrapper<'a, St, E> {
        #[pin]
        pub source: St,
        pub error_out: &'a mut Option<E>,
    }

    impl<'a, T, E, St: TryStream<Ok = T, Error = E>> Stream for TryStreamWrapper<'a, St, E> {
        type Item = T;
        
        fn size_hint(&self) -> (usize, Option<usize>) {
            self.source.size_hint()
        }

        fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
            let this = self.project();

            if this.error_out.is_some() {
                return Poll::Ready(None)
            }

            let next = ready!(this.source.try_poll_next(cx));

            Poll::Ready(
                match next {
                    Some(Ok(value)) => Some(value),
                    Some(Err(error)) => {
                        **this.error_out = Some(error);
                        None
                    }
                    None => None,
                }
            )
        }
    }
}

/// Call `f` with a filtered version of the [TryStream] `stream`
/// where each item in the stream is unwrapped. If an item is an [Err],
/// the stream yields [None] (i.e. terminates). `f` is still polled
/// until it returns a value. Finally, the return value of `f` is returned,
/// unless `stream` terminated early due to an error, in which case
/// the return value is dropped and the error is returned instead.
pub async fn with_handled_stream<T, E, R, St, F>(stream: St, f: F) -> Result<R, E> 
where 
    St: TryStream<Ok = T, Error = E>, 
    F: AsyncFnOnce(TryStreamWrapper<St, E>) -> R,
{
    let mut error_out = None;
    let handled_stream = TryStreamWrapper {
        source: stream,
        error_out: &mut error_out,
    };

    let r = f(handled_stream).await;
    if let Some(e) = error_out {
        Err(e)
    } else {
        Ok(r)
    }
}