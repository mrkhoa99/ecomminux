//! Loads: reads a file line by line, and streams the results back while the client is still sending.

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::HeaderValue;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::{Endpoint, Lines, LoadRequest, Split};
use ecomminux_kernel::command::{CommandError, Database};
use futures_util::StreamExt;
use futures_util::stream::poll_fn;
use tokio::sync::{Semaphore, mpsc};
use tokio::time::timeout;
use tracing::Instrument;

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
        tokio::select! {
            place = lines.reserve(), if !split.is_empty() => {
                let Ok(place) = place else { return };
                place.send(Lines::Next(split.take()));
            }
            bytes = timeout(NEXT_BYTES_WITHIN, body.next()), if !split.is_full() => match bytes {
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
    while !split.is_empty() {
        if lines.send(Lines::Next(split.take())).await.is_err() {
            return;
        }
    }
    let _ = lines.send(Lines::End).await;
}
