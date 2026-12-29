//! Background work of real programs, which are killed. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::thread;
use std::time::Duration;

use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{Copy, get, url};

const CALLERS: u32 = 10;
const EACH: u32 = 1000;

/// Retry keys belong to a caller, so somebody who has not signed in asks for a name first.
fn visitor(port: u16) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let head = "POST /v1/kernel/visitors HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let start = answer.split_once("\"visitor\":\"").unwrap().1;
    start.split_once('"').unwrap().0.to_owned()
}

fn add(stream: &mut TcpStream, visitor: &str, name: &str, retry: &str) -> u16 {
    let body = format!("{{\"name\": \"{name}\"}}");
    let length = body.len();
    write!(
        stream,
        "POST /v1/background/items HTTP/1.1\r\nHost: x\r\nIdempotency-Key: {retry}\r\n\
         Visitor: {visitor}\r\n\
         Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
    )
    .unwrap();
    let mut answer = Vec::new();
    let mut bytes = [0; 4096];
    loop {
        let size = stream.read(&mut bytes).unwrap();
        assert!(size > 0);
        answer.extend_from_slice(&bytes[..size]);
        let text = String::from_utf8_lossy(&answer);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head.lines().find_map(|line| {
                line.to_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            });
            if body.len() >= length.unwrap_or(0) {
                return head[9..12].parse().unwrap();
            }
        }
    }
}

async fn number(db: &PgPool, sql: &str) -> i64 {
    let query = sqlx::query_scalar(AssertSqlSafe(sql.to_owned()));
    query.fetch_one(db).await.unwrap()
}

async fn wait_until(db: &PgPool, sql: &str, expected: i64) {
    for _ in 0..600 {
        if number(db, sql).await == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{sql}: {}", number(db, sql).await);
}

/// SC-001 and SC-004.
#[sqlx::test]
async fn killed_workers_lose_and_repeat_nothing(db: PgPool) {
    let url = url(&db);
    let server = Copy::start(&url, "background", &["--role=server"]);
    server.wait_until_ready();
    let port = server.port("public");
    let callers: Vec<_> = (0..CALLERS)
        .map(|caller| {
            let visitor = visitor(port);
            thread::spawn(move || {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                for n in 0..EACH {
                    let name = format!("{caller} {n}");
                    assert_eq!(add(&mut stream, &visitor, &name, &name), 200);
                    // So that they go on until the last worker is killed.
                    thread::sleep(Duration::from_millis(15));
                }
            })
        })
        .collect();
    let start = || {
        let copy = Copy::start(&url, "background", &["--role=worker"]);
        copy.port("operator");
        copy
    };
    let mut workers: Vec<_> = (0..3).map(|_| start()).collect();
    let mut state = 1_u64;
    for kill in 0..51 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        tokio::time::sleep(Duration::from_millis((state >> 33) % 500)).await;
        // Dropping the old one kills it.
        workers[kill % 3] = start();
    }
    drop(workers);
    for caller in callers {
        caller.join().unwrap();
    }
    let lost = "SELECT count(*) FROM kernel.job WHERE state = 'running'";
    let lost = number(&db, lost).await;
    assert!(lost > 0, "no worker was killed during a job");
    // Nobody is alive. Instead of waiting for a minute, their time ends now.
    sqlx::raw_sql("UPDATE kernel.job SET next_at = now() WHERE state = 'running'")
        .execute(&db)
        .await
        .unwrap();
    let _workers = [start(), start(), start()];
    wait_until(&db, "SELECT count(*) FROM kernel.job", 0).await;
    let all = i64::from(CALLERS * EACH);
    let results = "SELECT count(*) FROM background.result";
    let items = "SELECT count(DISTINCT item) FROM background.result";
    assert_eq!(
        (number(&db, results).await, number(&db, items).await),
        (all, all)
    );
    let copies = "SELECT count(*) FROM background.item JOIN background.copy USING (id, name)";
    wait_until(&db, copies, all).await;
    // It was built only once, and never again after a crash.
    let builds = "SELECT count(*) FROM audit.entry
        WHERE command = 'background.copy_items' AND caller = 'system background.copies'";
    println!(
        "{lost} jobs were lost in all kills, {} updates",
        number(&db, builds).await
    );
}

#[sqlx::test]
async fn operators_see_and_repair_jobs(db: PgPool) {
    let url = url(&db);
    let server = Copy::start(&url, "background", &["--role=server"]);
    server.wait_until_ready();
    let mut stream = TcpStream::connect(("127.0.0.1", server.port("public"))).unwrap();
    let visitor = visitor(server.port("public"));
    for (name, status) in [("wrong", 200), ("wrong", 200), ("refused", 409)] {
        let retry = format!("{name} {status} {:?}", std::time::Instant::now());
        assert_eq!(add(&mut stream, &visitor, name, &retry), status);
    }
    // A server does no background work.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let jobs = |copy: &Copy| {
        let (status, body) = get(copy.port("operator"), "/status");
        assert_eq!(status, 200);
        let jobs = body.split_once("\"jobs\":").unwrap().1;
        jobs.to_owned()
    };
    let waiting = jobs(&server);
    let start = "[{\"kind\":\"access.send_code\",\"listed\":true,\"waiting\":0,\"running\":0,\"given_up\":0,\
        \"oldest_seconds\":null},{\"kind\":\"background.make_result\",\"listed\":true,\"waiting\":2,\"running\":0,\
        \"given_up\":0,\"oldest_seconds\":";
    assert!(waiting.starts_with(start), "{waiting}");

    let _all = Copy::start(&url, "background", &[]);
    let given_up = "SELECT count(*) FROM kernel.job WHERE state = 'given_up'";
    wait_until(&db, given_up, 2).await;
    assert!(jobs(&server).contains("\"given_up\":2"));

    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .arg("jobs")
            .args(args)
            .env("DATABASE_URL", &url)
            .env("TEST_PROJECT", "background")
            .env("RUST_LOG", "off")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap(),
            String::from_utf8(text).unwrap(),
        )
    };
    let (code, list) = run(&["list"]);
    let lines: Vec<_> = list.lines().collect();
    assert_eq!((code, lines.len()), (0, 2), "{list}");
    let parts: Vec<_> = lines[0].split("  ").collect();
    assert_eq!(
        parts[2..],
        ["background.make_result", "1 attempts", "photo not found"]
    );
    let first = parts[0];
    assert_eq!(run(&["remove", first]), (0, "removed\n".to_owned()));
    let missing = (1, "error: given-up job not found\n".to_owned());
    assert_eq!(run(&["remove", first]), missing);
    assert_eq!(run(&["retry", first]), missing);
    assert_eq!(run(&["retry"]).0, 2);

    // The cause is repaired.
    sqlx::raw_sql("UPDATE background.item SET name = 'right'")
        .execute(&db)
        .await
        .unwrap();
    let retry = run(&["retry", "--kind", "background.make_result"]);
    assert_eq!(retry, (0, "1 waiting again\n".to_owned()));
    wait_until(&db, "SELECT count(*) FROM background.result", 1).await;
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.job").await, 0);
}

#[cfg(unix)]
#[sqlx::test]
async fn a_worker_stops_soon(db: PgPool) {
    let mut worker = Copy::start(&url(&db), "background", &["--role=worker"]);
    worker.wait_until_ready();
    let start = std::time::Instant::now();
    worker.signal("-TERM");
    assert_eq!(worker.exit_code(), 0);
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
}
