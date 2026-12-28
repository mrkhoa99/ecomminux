//! A secret must not be in an answer, the database or the log. This test has its own file, because `tracing` shares settings
//! between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex};

use ecomminux_kernel::encryption::new_key;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{BOTH, GIVEN, PASSWORD, THE_GIVEN, THE_SECRET, start, start_with_keys};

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

#[sqlx::test]
async fn nobody_sees_a_secret(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    // Without a key, nothing can be saved.
    let shop = start(&db, BOTH).await;
    // Somebody has saved one before the setting became a secret.
    let old = "INSERT INTO setting.value (name, value) VALUES ('shop.password', 'an-old-one')";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    let mut texts = vec![format!("{:?}", shop.database)];
    let shown = shop.shown("shop.password").await;
    assert_eq!(
        (&shown["form"], &shown["source"]),
        (&json!("secret"), &Value::Null)
    );
    assert_eq!(shown["variable"], "TEST_SHOP_PASSWORD");
    texts.push(shown.to_string());
    let body = json!({"value": THE_SECRET});
    let (status, answer) = shop.send("PUT", "/shop.password", body.clone()).await;
    assert_eq!(status, 422);
    texts.push(answer.to_string());
    let (status, answer) = shop.save_secret(body).await;
    assert_eq!(status, 409);
    texts.push(answer.to_string());
    assert_eq!(
        GIVEN
            .get(&shop.database, &[])
            .await
            .unwrap()
            .unwrap()
            .reveal(),
        THE_GIVEN
    );
    texts.push(shop.shown("shop.given").await.to_string());

    // Now it is saved, and replaces the old one.
    let shop = start_with_keys(&db, &new_key().unwrap()).await;
    let version = &shown["values"][0]["version"];
    let body = json!({"value": THE_SECRET, "version": version});
    let (status, answer) = shop.save_secret(body).await;
    assert_eq!(status, 200, "{answer}");
    texts.push(answer.to_string());
    assert_eq!(shop.password().await, Ok(Some(THE_SECRET.to_owned())));
    texts.push(shop.shown("shop.password").await.to_string());
    texts.push(format!("{:?}", PASSWORD.get(&shop.database, &[]).await));
    // With a fingerprint of the request, somebody could try many passwords.
    let requests: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.request")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(requests, 0);

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("setting.set_secret"));
    for text in texts.iter().chain([&log]) {
        let lines = |secret| text.lines().filter(move |line| line.contains(secret));
        // The test itself has written this statement.
        let old = lines("an-old-one").filter(|line| !line.contains("INSERT INTO setting.value"));
        let found: Vec<_> = lines(THE_SECRET)
            .chain(lines(THE_GIVEN))
            .chain(old)
            .collect();
        assert!(found.is_empty(), "{found:?}");
    }
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables WHERE schemaname IN ('kernel', 'setting')",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    for table in tables {
        let sql = AssertSqlSafe(format!("SELECT t::text FROM {table} t"));
        let rows: Vec<String> = sqlx::query_scalar(sql).fetch_all(&db).await.unwrap();
        let rows = rows.join(" ");
        // PostgreSQL shows bytes as hexadecimal text.
        let bytes: String = THE_SECRET
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        for secret in [THE_SECRET, &bytes, "an-old-one"] {
            assert!(!rows.contains(secret), "{table}");
        }
    }
}
