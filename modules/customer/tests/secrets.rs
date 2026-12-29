//! Nobody finds a password, a session or a code in the database or the log. This test has its own file, because `tracing` shares
//! settings between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use sqlx::postgres::PgPool;
use support::{PASSWORD, session, shop};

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
async fn no_secret_is_in_the_database_or_the_log(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let shop = shop(&db).await;
    let (email, new) = ("anna@example.com", "another password");
    let mut secrets = vec![PASSWORD.to_owned(), new.to_owned()];
    secrets.push(session(shop.register(email).await));
    shop.register(email).await;
    secrets.push(session(shop.sign_in(email, PASSWORD).await));
    shop.sign_in(email, "wrong password").await;
    shop.sign_in("ben@example.com", "wrong password").await;
    secrets.push("wrong password".to_owned());
    shop.mailbox.fails.store(true, Ordering::Relaxed);
    let code = shop.code(email).await;
    shop.choose(&code, "short").await;
    shop.choose("unknown code", new).await;
    // One reset is still open, and its job has failed.
    let open = shop.code(email).await;
    let dump = dump(&shop).await;
    secrets.push(session(shop.choose(&code, new).await));
    let dump = dump + &self::dump(&shop).await;
    secrets.extend([code, open, "unknown code".to_owned()]);

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // The search looks in the right places.
    assert!(dump.contains("$argon2id$") && dump.contains("customer.send_reset"));
    assert!(log.contains("customer.sign_in"));
    for secret in &secrets {
        // PostgreSQL shows bytes as hexadecimal text.
        let bytes: String = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
        let end = secret.trim_start_matches("ecomminux_customer_");
        for text in [end, &bytes] {
            assert!(!dump.contains(text), "in the database");
            assert!(!log.contains(text), "in the log");
        }
    }
    // SQL statements at the lowest level have values of commands. Those lines are not ours.
    let ours: String = log
        .lines()
        .filter(|line| line.contains("ecomminux") || line.contains("customer:"))
        .collect();
    assert!(!ours.is_empty());
    for personal in [email, "ben@example.com", "Anna"] {
        assert!(!ours.contains(personal), "{personal}");
    }
    let audit = shop.texts("SELECT a::text FROM audit.entry a").await;
    assert!(audit.iter().all(|entry| !entry.contains(email)));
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
