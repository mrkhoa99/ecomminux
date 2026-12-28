//! Sends requests to real programs, which are killed and stopped. Needs PostgreSQL, see
//! `DATABASE_URL`.

mod support;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::{Copy, url};

const CLIENTS: u32 = 20;
const EACH: u32 = 50;

/// `None` if the connection was lost.
fn post(port: u16, address: &str, headers: &str, body: &str) -> Option<(u16, String)> {
    let stream = begin(port, address, headers, body)?;
    finish(stream)
}

fn begin(port: u16, address: &str, headers: &str, body: &str) -> Option<TcpStream> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let limit = Some(Duration::from_secs(20));
    stream.set_read_timeout(limit).ok()?;
    let text = format!(
        "POST {address} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{headers}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(text.as_bytes()).ok()?;
    Some(stream)
}

fn finish(mut stream: TcpStream) -> Option<(u16, String)> {
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    Some((head[9..12].parse().ok()?, body.to_owned()))
}

fn visitor(port: u16) -> Option<String> {
    let (status, body) = post(port, "/v1/kernel/visitors", "", "")?;
    assert_eq!(status, 200);
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    Some(body["visitor"].as_str().unwrap().to_owned())
}

#[sqlx::test]
async fn each_of_1000_changes_has_one_effect_although_programs_are_killed(db: PgPool) {
    let start = || {
        let copy = Copy::start(
            &url(&db),
            "http",
            &[
                "--role",
                "server",
                "--requests-per-minute=0",
                "--requests-at-once=0",
            ],
        );
        copy.wait_until_ready();
        copy
    };
    let mut copies = [start(), start()];
    let ports = Arc::new(Mutex::new(
        copies.each_ref().map(|copy| copy.port("public")),
    ));
    let lost = Arc::new(AtomicU32::new(0));
    let begin_time = Instant::now();

    let clients: Vec<_> = (0..CLIENTS)
        .map(|client| {
            let (ports, lost) = (Arc::clone(&ports), Arc::clone(&lost));
            thread::spawn(move || {
                let mut attempt = client;
                let mut port = || {
                    attempt += 1;
                    ports.lock().unwrap()[attempt as usize % 2]
                };
                let visitor = loop {
                    if let Some(visitor) = visitor(port()) {
                        break visitor;
                    }
                    thread::sleep(Duration::from_millis(20));
                };
                let mut answers = HashMap::new();
                for n in 0..EACH {
                    let text = format!("{client} {n}");
                    let headers = format!("Visitor: {visitor}\r\nIdempotency-Key: {n}\r\n");
                    let body = format!("{{\"text\": \"{text}\", \"wait_ms\": 20}}");
                    for round in 0.. {
                        assert!(begin_time.elapsed() < Duration::from_secs(100));
                        // Some clients leave before the answer.
                        if round == 0 && n % 5 == 0 {
                            drop(begin(port(), "/v1/first/notes", &headers, &body));
                            continue;
                        }
                        match post(port(), "/v1/first/notes", &headers, &body) {
                            Some((200, id)) => {
                                answers.insert(text, id);
                                break;
                            }
                            Some((503, _)) => {}
                            Some(other) => panic!("{other:?}"),
                            None => drop(lost.fetch_add(1, Ordering::Relaxed)),
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                answers
            })
        })
        .collect();

    let mut kills = 0;
    while clients.iter().any(|client| !client.is_finished()) {
        thread::sleep(Duration::from_millis(100));
        let place = kills % 2;
        copies[place].process.kill().unwrap();
        copies[place] = start();
        ports.lock().unwrap()[place] = copies[place].port("public");
        kills += 1;
    }
    let mut answers = HashMap::new();
    for client in clients {
        answers.extend(client.join().unwrap());
    }
    assert!(kills >= 5, "{kills} kills");
    assert!(lost.load(Ordering::Relaxed) >= 5, "{lost:?} lost");

    let saved: Vec<(String, i64)> = sqlx::query_as("SELECT text, id FROM first.note")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(saved.len(), 1000);
    let saved: HashMap<_, _> = saved
        .into_iter()
        .map(|(text, id)| (text, format!("\"{id}\"")))
        .collect();
    assert_eq!(saved, answers);
}

#[cfg(unix)]
#[sqlx::test]
async fn a_started_request_may_finish_when_the_program_stops(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "http", &[]);
    copy.wait_until_ready();
    let port = copy.port("public");
    let headers = format!(
        "Visitor: {}\r\nIdempotency-Key: a\r\n",
        visitor(port).unwrap()
    );
    let body = "{\"text\": \"a\", \"wait_ms\": 2000}";
    let stream = begin(port, "/v1/first/notes", &headers, body).unwrap();
    thread::sleep(Duration::from_millis(500));
    copy.signal("-TERM");
    let answer = finish(stream).unwrap();
    assert_eq!(answer, (200, "\"1\"".to_owned()));
    assert_eq!(copy.exit_code(), 0);
}

#[sqlx::test]
async fn two_endpoints_with_one_address_end_the_start_with_code_2(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "same address", &[]);
    assert_eq!(copy.exit_code(), 2);
    assert!(copy.log().contains("/v1/first/notes"), "{}", copy.log());
    let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname IN ('first', 'kernel')";
    let count: i64 = sqlx::query_scalar(schemas).fetch_one(&db).await.unwrap();
    assert_eq!(count, 0);
}
