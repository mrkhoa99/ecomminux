//! Nobody finds a key or the text of a visitor in the log or the database. This test has its own
//! file, because `tracing` shares settings between the tests of one program. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::json;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{request, start};

/// Collects the log.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every row of every table, as text.
async fn dump(db: &PgPool) -> String {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname IN ('kernel', 'shop', 'club')",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert!(tables.len() > 5);
    let mut all = String::new();
    for table in tables {
        let sql = format!("SELECT coalesce(string_agg(t::text, ' '), '') FROM {table} t");
        let rows: String = sqlx::query_scalar(AssertSqlSafe(sql))
            .fetch_one(db)
            .await
            .unwrap();
        all += &rows;
    }
    all
}

#[sqlx::test]
async fn keys_and_visitors_are_not_in_the_log_or_the_database(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let server = start(&db).await;
    let key = server.app(&["shop.edit", "shop.view"]).await;
    let made = server.send(request("POST", "/v1/kernel/visitors")).await;
    let visitor = made.json()["visitor"].as_str().unwrap().to_owned();

    let basket = request("POST", "/v1/shop/baskets")
        .retry("retry-1")
        .header("Visitor", &visitor)
        .json(&json!({"item": "anna@example.com"}));
    let done = server.send(basket.clone()).await;
    assert_eq!(done.status, 200);
    let refused = [
        basket.clone().header("Visitor", &visitor),
        request("GET", "/v1/admin/shop/items?name=bo@example.com"),
        request(
            "GET",
            format!("/v1/admin/shop/items?key={key}&visitor={visitor}"),
        )
        .key(&key),
        request("GET", format!("/v1/shop/{visitor}/{key}")),
        request("GET", "/v1/admin/shop/items").key(&format!("{key}x")),
        request("POST", "/v1/admin/shop/items")
            .key(&key)
            .retry("a")
            .json(&json!({"name": 5, "x": key})),
        request("GET", "/v1/shop/broken/panic").key(&key),
    ];
    let mut failed = Vec::new();
    for request in refused {
        let answer = server.send(request).await;
        answer.error();
        assert!(!answer.text.contains(&visitor) && !answer.text.contains(&key));
        failed.push(answer.request_id().to_owned());
    }
    let broken = request("PUT", "/v1/admin/shop/broken")
        .key(&key)
        .retry("b")
        .json(&json!({"how": "internal"}));
    let broken = server.send(broken).await;

    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // Every request has a line, with its ID and the pattern of its address.
    for id in failed.iter().chain([&done.request_id().to_owned()]) {
        assert!(text.contains(id), "{id}");
    }
    let id = broken.request_id();
    let lines = |part: &str| {
        text.lines()
            .filter(|l| l.contains(id) && l.contains(part))
            .count()
    };
    assert_eq!(
        lines("secret_cause"),
        1,
        "the log explains an internal error once"
    );
    assert_eq!(lines("address=\"/v1/admin/shop/broken\""), 1);
    // The recorder hears of a failure in its own task, and that still belongs to the request.
    assert_eq!(lines("the recorder heard of shop.break"), 1);
    // SQL statements at the lowest level have values of commands. Those lines are not ours.
    let ours: String = text
        .lines()
        .filter(|line| line.contains("ecomminux"))
        .collect();
    assert!(!ours.is_empty());
    for personal in ["anna@example.com", "bo@example.com"] {
        assert!(!ours.contains(personal), "{personal}");
    }
    let saved = dump(&db).await;
    assert!(saved.contains("visitor "));
    for secret in [&visitor[..], &key, &key[key.len() - 30..], &visitor[..32]] {
        assert!(!text.contains(secret), "in the log");
        assert!(!saved.contains(secret), "in the database");
    }
}
