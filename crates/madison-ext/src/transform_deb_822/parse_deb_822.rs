use futures::stream::FusedStream;
use futures::{Stream, StreamExt as _};
use pin_project::pin_project;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::{slice, vec};

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(untagged))]
pub enum Deb822Value {
    Str(String),
    Entries(Vec<Vec<String>>),
}

pub type Deb822Entry = (String, Deb822Value);

#[derive(Debug, Clone)]
pub struct Deb822Item(pub Vec<Deb822Entry>);

impl IntoIterator for Deb822Item {
    type Item = Deb822Entry;
    type IntoIter = vec::IntoIter<Self::Item>;
    fn into_iter(self) -> Self::IntoIter {
        let Self(inner) = self;
        inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a Deb822Item {
    type Item = &'a Deb822Entry;
    type IntoIter = slice::Iter<'a, Deb822Entry>;
    fn into_iter(self) -> Self::IntoIter {
        let Deb822Item(inner) = self;
        inner.into_iter()
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Deb822Item {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer
    {
        let mapped = self.into_iter().map(|(a, b)| (a, b));
        serializer.collect_map(mapped)
    }
}

#[pin_project]
#[must_use = "streams do nothing unless polled"]
struct Deb822DocumentStream<St: FusedStream<Item = String>> {
    #[pin]
    stream: St,

    /// Holds a [Deb822Value::Str] that needs to be returned on next poll,
    /// or a [Deb822Value::Entries] that is potentially still being built.
    next_item: Option<Deb822Entry>,
}

/// Parse a line that is known to contain the key and the colon delimiter,
/// and decide whether it is a [Deb822Value::Str] or the start of a
/// [Deb822Value::Entries].
fn parse_key_line(line: &str) -> Deb822Entry {
    let (mut key, mut same_line_value) =
        line.split_once(":")
        .unwrap_or(("", &line)); // Key is empty if there was no colon delimiter.

    // Use trimmed values (key, value) from the provided line.
    (key, same_line_value) = (key.trim(), same_line_value.trim());

    // If:
    //  1. We got a key and value in one line, or
    //  2. we parsed an empty key/no delimiter
    //  Treat it as a [Deb822Value::Str].
    // Otherwise, start building a vector of entries.
    if key.is_empty() || !same_line_value.is_empty() {
        (key.into(), Deb822Value::Str(same_line_value.into()))
    } else {
        (key.into(), Deb822Value::Entries(Vec::new()))
    }
}

/// Like [ready] but also propagates return of [Option::None].
/// In other words, causes this stream to immediately terminate
/// if the inner stream terminates.
macro_rules! ready_and_next {
    ($e:expr) => {
        match $e {
            Poll::Ready(option) => match option {
                Option::Some(v) => v,
                Option::None => {
                    return Poll::Ready(Option::None)
                },
            },
            Poll::Pending => {
                return Poll::Pending;
            }
        }
    }
}

impl<St: FusedStream<Item = String>> Stream for Deb822DocumentStream<St> {
    type Item = Deb822Entry;

    fn poll_next(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Deb822Entry>> {
        let mut this = self.project();

        // Either get the stored next_item or generate from the next line (from the inner stream).
        if this.next_item.is_none() {
            // [this.next_item] was empty, which means the next line we receive is
            // a header line (should contain at least key and colon delimiter).
            let header_line = ready_and_next!(this.stream.as_mut().poll_next(cx));
            *this.next_item = Some(parse_key_line(&header_line))
        }

        let values = match this.next_item.as_mut().unwrap() {
            // If we got a Deb822Value::Str, we can return it immediately.
            (_, Deb822Value::Str(_)) => {
                return Poll::Ready(this.next_item.take());
            },

            (_, Deb822Value::Entries(values)) =>
                values,
        };

        // We need to build a `Deb822Value::Entries`.
        // Continue building `values` until the stream ends or we end up parsing a non-
        // indented line (in which case we save that value for the next poll invocation).
        let some_entries = loop {
            let Some(next_line) = ready!(this.stream.as_mut().poll_next(cx)) else {
                // Inner stream terminated; stop here and return what we have
                break this.next_item.take();
            };
            if next_line == next_line.trim_start() { // we found the next header line
                let next_item = parse_key_line(&next_line);
                break this.next_item.replace(next_item);
            }

            let curr_line_split = next_line.split_whitespace().map(|x| x.into()).collect();
            values.push(curr_line_split);
        };

        Poll::Ready(some_entries)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (source_min, source_max) = self.stream.size_hint();
        let our_min = if source_min > 0 { 1 } else { 0 };
        (our_min, source_max)
    }
}

/// Reads `file` as a single Deb822 entry.
/// # Arguments
/// * file: A Stream of lines.
pub fn parse_deb_822_lines(
    item: impl Stream<Item = String>,
) -> impl Stream<Item = Deb822Entry> {
    Deb822DocumentStream {
        stream: item.fuse(),
        next_item: None,
    }
}

pub async fn collect_deb_822_lines(
    item: impl Stream<Item = String>,
) -> Deb822Item {
    let stream = parse_deb_822_lines(item);
    let entries = stream.collect().await;
    Deb822Item(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{file_to_async_lines, unpack_data_file};

    #[tokio::test]
    async fn no_blank_keys_or_empty_values_for_valid_input() {
        unpack_data_file!(
            release_file_lines, "Release", file_to_async_lines;
        );

        let document = parse_deb_822_lines(release_file_lines);

        let all_keys_populated = document
            .inspect(|x| println!("{:#?}", x))
            .all(async |(k, v)| !k.is_empty() && match v {
                Deb822Value::Str(string) =>
                    !string.is_empty(),
                Deb822Value::Entries(entries) =>
                    !entries.iter().flatten().any(|x| x.is_empty()),
            })
            .await;

        assert!(all_keys_populated);
    }
}
