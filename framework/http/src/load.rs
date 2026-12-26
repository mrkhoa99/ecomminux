//! Loads: reads a file line by line, and streams the results back while the client is still sending.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::HeaderValue;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::{Endpoint, Line, Lines, LoadRequest};
use ecomminux_kernel::command::{CommandError, Database};
use futures_util::StreamExt;
use futures_util::stream::poll_fn;
use tokio::sync::{Semaphore, mpsc};
use tokio::time::timeout;
use tracing::Instrument;

const LARGEST_LINE: usize = 1024 * 1024;

/// How many lines the server reads before it runs them.
const LINES_AT_ONCE: usize = 100;
const BYTES_AT_ONCE: usize = 1024 * 1024;

/// A client that sends nothing for this long is gone.
const NEXT_BYTES_WITHIN: Duration = Duration::from_secs(30);

/// Many clients read the answer only after they have sent everything. If the server waited for them,
/// both would wait for ever. So results wait in memory, up to this many bytes.
const WAITING_RESULTS: usize = 32 * 1024 * 1024;

/// With so many waiting results, a client that reads nothing for this long is gone.
const READ_WITHIN: Duration = Duration::from_secs(60);

/// Checks the request, and answers while the load runs.
pub(crate) async fn answer(
    endpoint: &Endpoint,
    database: Database,
    caller: Caller,
    address: BTreeMap<String, String>,
    body: Body,
) -> Result<Response, CommandError> {
    let (send_lines, lines) = mpsc::channel(1);
    let (results, mut next_results) = mpsc::channel::<Vec<u8>>(1);
    let request = LoadRequest {
        database,
        caller,
        address,
        lines,
        results,
    };
    let work = endpoint.load(request).await?;

    let (to_client, mut from_load) = mpsc::unbounded_channel::<Vec<u8>>();
    let room = Arc::new(Semaphore::new(WAITING_RESULTS));
    let used = Arc::clone(&room);
    let keep = {
        let to_client = to_client.clone();
        async move {
            while let Some(text) = next_results.recv().await {
                let size = u32::try_from(text.len().min(WAITING_RESULTS)).unwrap_or(u32::MAX);
                match timeout(READ_WITHIN, room.acquire_many(size)).await {
                    Ok(Ok(permit)) => permit.forget(),
                    _ => {
                        tracing::warn!("the client of a load does not read the results");
                        return;
                    }
                }
                if to_client.send(text).is_err() {
                    return;
                }
            }
        }
    };
    let all = async move {
        tokio::select! {
            // The client has left.
            () = to_client.closed() => {}
            // Ends when the load ends, because then nobody sends more results.
            () = keep => {}
            // Only the reader can end before the load.
            () = async { tokio::join!(read(body, send_lines), work); std::future::pending().await } => {}
        }
    };
    tokio::spawn(all.in_current_span());

    let results = poll_fn(move |context| {
        from_load.poll_recv(context).map(|text| {
            let text = text?;
            used.add_permits(text.len().min(WAITING_RESULTS));
            Some(Ok::<_, io::Error>(Bytes::from(text)))
        })
    });
    let mut response = Body::from_stream(results).into_response();
    let lines = HeaderValue::from_static("application/jsonl");
    response.headers_mut().insert(CONTENT_TYPE, lines);
    Ok(response)
}

/// Reads while the lines before are running, but never much more than the next ones.
async fn read(body: Body, lines: mpsc::Sender<Lines>) {
    let mut body = body.into_data_stream();
    let mut split = Split::default();
    loop {
        let is_full = split.ready.len() >= LINES_AT_ONCE || split.ready_bytes >= BYTES_AT_ONCE;
        tokio::select! {
            place = lines.reserve(), if !split.ready.is_empty() => {
                let Ok(place) = place else { return };
                place.send(Lines::Next(split.take()));
            }
            bytes = timeout(NEXT_BYTES_WITHIN, body.next()), if !is_full => match bytes {
                Ok(Some(Ok(bytes))) => split.add(&bytes),
                // The connection is lost, so the last line may be cut off.
                Ok(Some(Err(_))) => return,
                Ok(None) => break,
                Err(_) => {
                    let _ = lines.send(Lines::TooSlow).await;
                    return;
                }
            },
        }
    }
    split.end_of_line();
    while !split.ready.is_empty() {
        if lines.send(Lines::Next(split.take())).await.is_err() {
            return;
        }
    }
    let _ = lines.send(Lines::End).await;
}

/// Makes lines out of bytes.
#[derive(Default)]
struct Split {
    /// The line that is not complete yet.
    line: Vec<u8>,
    too_large: bool,
    /// How many lines there were before it.
    number: u32,
    ready: VecDeque<Line>,
    ready_bytes: usize,
}

impl Split {
    fn add(&mut self, mut bytes: &[u8]) {
        while let Some(end) = bytes.iter().position(|byte| *byte == b'\n') {
            self.add_to_line(&bytes[..end]);
            self.end_of_line();
            bytes = &bytes[end + 1..];
        }
        self.add_to_line(bytes);
    }

    fn add_to_line(&mut self, bytes: &[u8]) {
        self.too_large |= self.line.len() + bytes.len() > LARGEST_LINE;
        if self.too_large {
            // The rest is read, but not kept.
            self.line = Vec::new();
        } else {
            self.line.extend_from_slice(bytes);
        }
    }

    fn end_of_line(&mut self) {
        self.number = self.number.saturating_add(1);
        let mut text = std::mem::take(&mut self.line);
        let too_large = std::mem::take(&mut self.too_large);
        // Some programs on Windows begin a file with this mark.
        if self.number == 1 && text.starts_with(b"\xef\xbb\xbf") {
            text.drain(..3);
        }
        if !too_large && text.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        self.ready_bytes += text.len();
        self.ready.push_back(Line {
            number: self.number,
            text: (!too_large).then_some(text),
        });
    }

    /// The next lines to run.
    fn take(&mut self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut bytes = 0;
        while lines.len() < LINES_AT_ONCE && bytes < BYTES_AT_ONCE {
            let Some(line) = self.ready.pop_front() else {
                break;
            };
            bytes += line.text.as_ref().map_or(0, Vec::len);
            lines.push(line);
        }
        self.ready_bytes -= bytes;
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(parts: &[&[u8]]) -> Vec<(u32, Option<String>)> {
        let mut split = Split::default();
        parts.iter().for_each(|part| split.add(part));
        split.end_of_line();
        let mut lines = Vec::new();
        while !split.ready.is_empty() {
            let next = split.take();
            assert!(next.len() <= LINES_AT_ONCE);
            lines.extend(next);
        }
        assert_eq!(split.ready_bytes, 0);
        let text = |text: Vec<u8>| String::from_utf8_lossy(&text).into_owned();
        let lines = lines.into_iter();
        lines
            .map(|line| (line.number, line.text.map(text)))
            .collect()
    }

    #[test]
    fn a_file_becomes_lines_wherever_it_is_cut() {
        let file = b"\xef\xbb\xbfa\n\n  \r\nbc\r\nd\n\ne";
        let line = |number, text: &str| (number, Some(text.to_owned()));
        let expected = [line(1, "a"), line(4, "bc\r"), line(5, "d"), line(7, "e")];
        for first in 0..file.len() {
            for second in first..file.len() {
                let parts = [&file[..first], &file[first..second], &file[second..]];
                assert_eq!(split(&parts), expected);
            }
        }
        assert_eq!(split(&[]), []);
        assert_eq!(split(&[b"a\n"]), [line(1, "a")]);
    }

    #[test]
    fn a_line_can_have_one_megabyte() {
        let line = "x".repeat(LARGEST_LINE);
        let file = format!(
            "{line}\n{line}x\nshort\n{line}{line}{line}\n{}",
            "\n".repeat(3)
        );
        for size in [1000, file.len()] {
            let parts: Vec<_> = file.as_bytes().chunks(size).collect();
            let lines = split(&parts);
            let sizes = lines
                .iter()
                .map(|(number, text)| (*number, text.as_ref().map(String::len)));
            let sizes: Vec<_> = sizes.collect();
            assert_eq!(
                sizes,
                [(1, Some(LARGEST_LINE)), (2, None), (3, Some(5)), (4, None)]
            );
        }
    }
}
