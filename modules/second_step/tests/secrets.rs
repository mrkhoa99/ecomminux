//! SC-003: nobody finds the secret of a phone or a spare code in the database or the log. This test has its own file, because `tracing`
//! shares settings between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{App, OLGA, session, shop};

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

#[sqlx::test(migrations = false)]
async fn no_secret_of_a_phone_is_in_the_database_or_the_log(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let first = shop.add_phone(&olga).await;
    shop.setup(&olga, json!({"code": first.wrong()})).await;
    let mut dump = dump(&shop).await;
    let second = App::of(shop.setup(&olga, json!({"code": first.code(0)})).await);
    dump += &self::dump(&shop).await;
    assert_eq!(shop.phone(&olga, "PUT", &second.code(0)).await.0, 200);
    let open = shop.password(OLGA).await;
    session(shop.answer(&open, &second.spares[0]).await);
    dump += &self::dump(&shop).await;
    let audit = shop.texts("SELECT c::text FROM audit.entry_change c").await;
    for event in ["added", "spare_code_used"] {
        assert!(audit.iter().any(|entry| entry.contains(event)), "{event}");
    }
    assert_eq!(shop.phone(&olga, "DELETE", &second.spares[1]).await.0, 200);
    dump += &self::dump(&shop).await;
    assert!(dump.contains("removed"));

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // The search looks in the right places.
    assert!(log.contains("second_step.check_answer") && dump.contains("$argon2id$"));
    let mut secrets = vec![first.secret, second.secret];
    for spare in first.spares.into_iter().chain(second.spares) {
        secrets.push(spare.replace('-', ""));
        secrets.push(spare);
    }
    for secret in &secrets {
        // PostgreSQL shows bytes as hexadecimal text.
        let bytes: String = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
        for text in [secret, &bytes] {
            assert!(!dump.contains(text), "in the database");
            assert!(!log.contains(text), "in the log");
        }
    }
}

/// Every row of every table, as text.
async fn dump(shop: &support::Shop) -> String {
    let tables = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema')";
    let mut dump = String::new();
    for table in shop.texts(tables).await {
        let rows = shop.texts(&format!("SELECT t::text FROM {table} t")).await;
        dump += &rows.join("\n");
    }
    dump
}
