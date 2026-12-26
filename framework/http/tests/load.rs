//! Loads over real connections: long, broken and slow input, and clients that read late or not at all.
//! Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use ecomminux_kernel::access::SwitchOff;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Answer, Request, TEST, request, start};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const ADDRESS: &str = "/v1/shop/shelves/a/items";

fn load(key: &str, file: &str) -> Request {
    let load = request("POST", ADDRESS).key(key);
    load.header("Content-Type", "application/jsonl")
        .bytes(file.as_bytes())
}

/// The JSON of each line. Undoes the chunks of HTTP.
fn lines(answer: &str) -> Vec<Value> {
    let mut text = String::new();
    let mut rest = answer;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size, 16).unwrap();
        let Some(chunk) = after.get(..size) else {
            break;
        };
        text += chunk;
        rest = after.get(size + 2..).unwrap_or_default();
    }
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn item(key: impl std::fmt::Display) -> String {
    json!({ "key": key.to_string() }).to_string()
}

async fn items(db: &PgPool) -> i64 {
    let sql = "SELECT count(*) FROM shop.item";
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn each_line_has_its_result(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let long = "x".repeat(1024 * 1024);
    let file = [
        item("a"),
        item("b"),
        "{\"key\": \"c\"".to_owned(),
        String::new(),
        "[1]".to_owned(),
        "{\"key\": 5, \"other\": 1}".to_owned(),
        item("a"),
        json!({"key": "d", "how": "conflict"}).to_string(),
        json!({"key": "e", "how": "internal"}).to_string(),
        json!({"key": "f", "how": "panic"}).to_string(),
        json!({"key": "g", "note": long}).to_string(),
        json!({"key": "known"}).to_string(),
        item("k".repeat(201)),
        json!({"key": "last"}).to_string(),
    ];
    let answer = server.send(load(&key, &file.join("\n"))).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("content-type"), Some("application/jsonl"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    answer.request_id();
    assert!(!answer.text.contains("secret"));
    let lines = lines(&answer.text);
    let short = lines.iter().map(|line| {
        let fields = ["line", "key", "result", "code"].iter();
        let fields: Vec<_> = fields
            .filter_map(|field| line.get(field).cloned())
            .collect();
        Value::Array(fields)
    });
    let refused = |line: u32, key: &str, code: &str| json!([line, key, "refused", code]);
    let expected = [
        json!([1, "a", "added"]),
        json!([2, "b", "added"]),
        json!([3, "refused", "unreadable_line"]),
        json!([5, "refused", "unreadable_line"]),
        json!([6, "refused", "invalid_input"]),
        refused(7, "a", "repeated_key"),
        refused(8, "d", "conflict"),
        refused(9, "e", "internal"),
        refused(10, "f", "internal"),
        json!([11, "refused", "line_too_large"]),
        json!([12, "known", "unchanged"]),
        json!([13, "added"]),
        json!([14, "last", "added"]),
        json!([]),
    ];
    assert_eq!(short.collect::<Vec<_>>(), expected);
    let problems = json!([
        {"field": "other", "code": "unknown_field", "message": "This endpoint does not know this field"},
        {"field": "key", "code": "invalid", "message": "This value is not valid"},
    ]);
    assert_eq!(lines[4]["problems"], problems);
    assert_eq!(lines[5]["detail"], "line 1 has the same key");
    assert_eq!(lines[10]["id"], "77");
    let end = json!({"end": {"added": 4, "changed": 0, "unchanged": 1, "refused": 8}});
    assert_eq!(lines[13], end);
    assert_eq!(items(&db).await, 4);

    let answer = server.send(load(&key, "")).await;
    let end = json!({"end": {"added": 0, "changed": 0, "unchanged": 0, "refused": 0}});
    assert_eq!(self::lines(&answer.text), [end]);
}

#[sqlx::test]
async fn a_wrong_request_is_refused_before_the_file(db: PgPool) {
    let server = start(&db).await;
    let edit = server.app(&["shop.edit"]).await;
    let view = server.app(&["shop.view"]).await;
    let file = item("a");
    let refused = async |request: Request| server.send(request).await.error();
    let error = |status: u16, code: &str| (status, code.to_owned());
    let no_key = request("POST", ADDRESS)
        .header("Content-Type", "application/jsonl")
        .bytes(file.as_bytes());
    assert_eq!(refused(no_key).await, error(401, "not_allowed"));
    assert_eq!(refused(load(&view, &file)).await, error(403, "not_allowed"));
    let json = request("POST", ADDRESS).key(&edit).json(&json!({}));
    assert_eq!(refused(json).await, error(415, "wrong_content_type"));
    let retry = load(&edit, &file).retry("1");
    assert_eq!(refused(retry).await, error(400, "retry_key_not_supported"));
    let wrong = load(&edit, &file).at("/v1/shop/shelves/B/items");
    assert_eq!(refused(wrong).await, error(422, "invalid_input"));
    let query = load(&edit, &file).at(&format!("{ADDRESS}?a=1"));
    assert_eq!(refused(query).await, error(422, "invalid_input"));
    let read = request("GET", ADDRESS).key(&edit);
    assert_eq!(refused(read).await, error(405, "wrong_method"));
    assert_eq!(items(&db).await, 0);
    // The other name of the same type.
    let other = request("POST", ADDRESS).key(&edit);
    let other = other.header("Content-Type", "application/x-ndjson; charset=utf-8");
    let answer = server.send(other.bytes(file.as_bytes())).await;
    assert_eq!(answer.status, 200);
}

async fn open(port: u16, key: &str, length: usize) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!(
        "POST {ADDRESS} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nAuthorization: Bearer {key}\r\n\
         Content-Type: application/jsonl\r\nContent-Length: {length}\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream
}

/// Reads until the text has come.
async fn read_until(stream: &mut TcpStream, seen: &mut String, text: &str) {
    let work = async {
        let mut bytes = [0; 4096];
        while !seen.contains(text) {
            let size = stream.read(&mut bytes).await.unwrap();
            assert!(size > 0, "{seen}");
            *seen += std::str::from_utf8(&bytes[..size]).unwrap();
        }
    };
    let work = tokio::time::timeout(Duration::from_secs(10), work);
    work.await.expect("the text comes in time");
}

#[sqlx::test]
async fn results_come_while_the_file_is_sent(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let first = item("a") + "\n" + &item("b") + "\n{\"key\"";
    let rest = ": \"c\"}";
    let mut stream = open(server.port, &key, first.len() + rest.len()).await;
    stream.write_all(first.as_bytes()).await.unwrap();
    let mut seen = String::new();
    read_until(&mut stream, &mut seen, "\"line\":2").await;
    assert!(!seen.contains("\"line\":3"));
    stream.write_all(rest.as_bytes()).await.unwrap();
    read_until(&mut stream, &mut seen, "\"end\"").await;
    assert_eq!(items(&db).await, 3);
}

/// The last line may be cut off, so it does not count, even if it looks complete.
#[sqlx::test]
async fn a_lost_connection_ends_the_load(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let file = item("a") + "\n" + &item("b");
    let mut stream = open(server.port, &key, file.len() + 5).await;
    stream.write_all(file.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    let answer = Answer::read(stream).await;
    assert!(!answer.text.contains("end"), "{answer:?}");
    // Another load has a place, also after many that were lost.
    for _ in 0..20 {
        let mut lost = open(server.port, &key, 1000).await;
        lost.write_all(b"{").await.unwrap();
        drop(lost);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let answer = server.send(load(&key, &item("z"))).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(items(&db).await, 2);
}

/// Python and Ruby do this. The results are larger than all buffers of the connection.
#[sqlx::test]
async fn a_client_can_read_everything_at_the_end(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let note = "x".repeat(150);
    let line = |n: u32| json!({"key": format!("known {n} {note}")}).to_string();
    let file: Vec<_> = (0..60_000).map(line).collect();
    // `send` reads only after the whole file is sent.
    let answer = server.send(load(&key, &file.join("\n"))).await;
    assert!(answer.text.len() > 12_000_000, "{}", answer.text.len());
    let lines = lines(&answer.text);
    assert_eq!(lines.len(), 60_001);
    let numbers = lines.iter().zip(1..).take(60_000);
    assert!(
        numbers
            .into_iter()
            .all(|(line, number)| line["line"] == number)
    );
    let end = json!({"end": {"added": 0, "changed": 0, "unchanged": 60_000, "refused": 0}});
    assert_eq!(lines[60_000], end);
}

#[sqlx::test]
async fn a_caller_can_lose_the_permission(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let (first, rest) = (item("a") + "\n", item("b") + "\n" + &item("known"));
    let mut stream = open(server.port, &key, first.len() + rest.len()).await;
    stream.write_all(first.as_bytes()).await.unwrap();
    let mut seen = String::new();
    read_until(&mut stream, &mut seen, "\"line\":1").await;
    let caller = server.database.caller_of(&key).await.unwrap();
    let off = SwitchOff {
        caller: caller.id().unwrap(),
    };
    server.database.execute(&TEST, &off).await.unwrap();
    stream.write_all(rest.as_bytes()).await.unwrap();
    read_until(&mut stream, &mut seen, "\"end\"").await;
    assert_eq!(seen.matches("\"unknown_caller\"").count(), 2, "{seen}");
    assert!(seen.contains("\"added\":1") && seen.contains("\"refused\":2"));
    assert_eq!(items(&db).await, 1);
}

#[sqlx::test]
async fn only_eight_loads_run_at_the_same_time(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let mut open_loads = Vec::new();
    for n in 0..8 {
        let mut stream = open(server.port, &key, 1000).await;
        let line = item(n) + "\n";
        stream.write_all(line.as_bytes()).await.unwrap();
        read_until(&mut stream, &mut String::new(), "\"line\":1").await;
        open_loads.push(stream);
    }
    let answer = server.send(load(&key, &item("x"))).await;
    assert_eq!(answer.error(), (503, "temporary".to_owned()));
    // Others are not in the way.
    let add = request("POST", "/v1/shop/items").key(&key).retry("1");
    let add = server.send(add.json(&json!({"name": "a"}))).await;
    assert_eq!(add.status, 200);
    drop(open_loads);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let answer = server.send(load(&key, &item("x"))).await;
    assert_eq!(answer.status, 200, "{answer:?}");
}

/// Lines with the same mark run one after the other, and others at the same time.
#[sqlx::test]
async fn lines_run_at_the_same_time_but_in_order(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let line = |n: usize, mark: &str| json!({"key": format!("{n}"), "mark": mark, "wait_ms": 100});
    let marks = ["a", "b", "a", "c", "b", "a", "d", "a"];
    let file = marks.iter().enumerate();
    let file: Vec<_> = file.map(|(n, mark)| line(n, mark).to_string()).collect();
    let answer = server.send(load(&key, &file.join("\n"))).await;
    assert_eq!(lines(&answer.text).len(), 9);
    let log: Vec<(String, f64, f64)> = sqlx::query_as(
        "SELECT name, extract(epoch FROM began)::float8, extract(epoch FROM ended)::float8
         FROM shop.item ORDER BY name",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    let mut together = 0;
    for (n, first) in log.iter().enumerate() {
        for (m, second) in log.iter().enumerate().skip(n + 1) {
            if marks[n] == marks[m] {
                assert!(first.2 <= second.1, "{log:?}");
            } else if first.1 < second.2 && second.1 < first.2 {
                together += 1;
            }
        }
    }
    assert!(together > 0, "{log:?}");
}

/// The database is away for a moment. The load waits, and does not refuse the lines.
#[sqlx::test]
async fn a_load_waits_for_the_database(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let mut lock = db.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE shop.item")
        .execute(&mut *lock)
        .await
        .unwrap();
    let file = (0..5).map(item).collect::<Vec<_>>().join("\n");
    let answer = tokio::spawn(load(&key, &file).send(server.port));
    // Longer than the 5 seconds that a command may take.
    tokio::time::sleep(Duration::from_secs(7)).await;
    lock.rollback().await.unwrap();
    let lines = lines(&answer.await.unwrap().text);
    let end = json!({"end": {"added": 5, "changed": 0, "unchanged": 0, "refused": 0}});
    assert_eq!(lines[5], end);
    assert_eq!(items(&db).await, 5);
}

/// More results than the server keeps in memory. That is no problem for a client that reads them.
#[sqlx::test]
async fn results_can_be_larger_than_the_memory_for_them(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let field = |n: u32| (format!("f{n}"), json!(1));
    let line = Value::Object((0..25).map(field).collect()).to_string() + "\n";
    let file = line.repeat(20_000);
    let (mut reader, mut writer) = open(server.port, &key, file.len()).await.into_split();
    let send = async move {
        writer.write_all(file.as_bytes()).await.unwrap();
        writer
    };
    let read = async {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await.unwrap();
        bytes
    };
    let work = async { tokio::join!(send, read) };
    let work = tokio::time::timeout(Duration::from_secs(50), work);
    let (_, bytes) = work.await.expect("the load ends");
    assert!(bytes.len() > 34 * 1024 * 1024, "{}", bytes.len());
    let end = String::from_utf8_lossy(&bytes[bytes.len() - 200..]).into_owned();
    assert!(end.contains("\"refused\":20000}}"), "{end}");
}
