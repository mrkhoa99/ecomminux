//! Shared by several test files.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use sqlx::postgres::PgConnectOptions;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Passes bytes to PostgreSQL. When a client sends `COMMIT`, it cuts the connection for the numbers
/// in `cut`: before PostgreSQL sees the message, or after.
pub(crate) async fn proxy(
    server: &PgConnectOptions,
    cut: fn(u32) -> Option<bool>,
) -> PgConnectOptions {
    let target = (server.get_host().to_owned(), server.get_port());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let commits = Arc::new(AtomicU32::new(0));
    tokio::spawn(async move {
        loop {
            let (client, _) = listener.accept().await.unwrap();
            let server = TcpStream::connect(&target).await.unwrap();
            let commits = Arc::clone(&commits);
            tokio::spawn(async move {
                let (mut from_client, mut to_client) = client.into_split();
                let (mut from_server, mut to_server) = server.into_split();
                // After a cut, answers are dropped, but the client's connection stays open until
                // PostgreSQL is done. The test can then look at the data at once.
                let silent = Arc::new(AtomicBool::new(false));
                let is_silent = Arc::clone(&silent);
                let answers = tokio::spawn(async move {
                    let mut buffer = vec![0; 65536];
                    while let Ok(count @ 1..) = from_server.read(&mut buffer).await {
                        if !is_silent.load(Ordering::SeqCst)
                            && to_client.write_all(&buffer[..count]).await.is_err()
                        {
                            return;
                        }
                    }
                });
                let mut buffer = vec![0; 65536];
                while let Ok(count @ 1..) = from_client.read(&mut buffer).await {
                    let bytes = &buffer[..count];
                    let is_commit = bytes.windows(6).any(|part| part == b"COMMIT");
                    let cut = is_commit
                        .then(|| cut(commits.fetch_add(1, Ordering::Relaxed)))
                        .flatten();
                    if let Some(seen_by_server) = cut {
                        silent.store(true, Ordering::SeqCst);
                        if seen_by_server {
                            to_server.write_all(bytes).await.unwrap();
                            // Lets PostgreSQL finish before it notices the closed connection.
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                        answers.abort();
                        return;
                    }
                    if to_server.write_all(bytes).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    server.clone().host("127.0.0.1").port(port)
}
