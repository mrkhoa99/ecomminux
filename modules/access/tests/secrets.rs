//! Nobody finds a password, a sign-in, an answer or a code in the database or the log. This test has its own file, because `tracing` shares
//! settings between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use access::api::{SignInStep, add_step};
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, OWNER, PASSWORD, shop_with};

/// Everybody except the owner needs a word.
struct Word;

impl Module for Word {
    fn name(&self) -> &'static str {
        "word"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_step(Arc::new(Self))]
    }
}

impl SignInStep for Word {
    fn name(&self) -> &'static str {
        "word"
    }
    fn is_needed<'a>(&'a self, _: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move { Ok(staff != 1) })
    }
    fn check<'a>(&'a self, _: &'a Database, _: i64, _: &'a str) -> Answering<'a, bool> {
        Box::pin(async move { Ok(false) })
    }
}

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
    let shop = shop_with(&db, vec![Box::new(Word)]).await;
    let new = "another long password";
    let mut secrets = vec![PASSWORD.to_owned(), new.to_owned()];
    secrets.push(shop.owner().await);
    let (_, open) = shop.colleague_with_step(ANNA).await;
    secrets.push(open["continue"].as_str().unwrap().to_owned());
    secrets.push(open["device"].as_str().unwrap().to_owned());
    let body = json!({"continue": open["continue"], "step": "word", "answer": "a wrong answer"});
    shop.send(None, "POST", "admin/access/sessions/steps", body)
        .await;
    secrets.push("a wrong answer".to_owned());
    shop.sign_in(ANNA, "a wrong password").await;
    shop.sign_in("ben@example.com", "a wrong password").await;
    secrets.push("a wrong password".to_owned());
    shop.mailbox.fails.store(true, Ordering::Relaxed);
    let code = shop.reset(ANNA).await;
    shop.choose(&code, "short").await;
    shop.choose("unknown code", new).await;
    let open = shop.reset(ANNA).await;
    let dump = dump(&shop).await;
    assert_eq!(shop.choose(&code, new).await.0, 200);
    let dump = dump + &self::dump(&shop).await;
    secrets.extend([code, open, "unknown code".to_owned()]);
    secrets.extend(shop.mails().into_iter().map(|mail| mail.code));

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // The search looks in the right places.
    assert!(dump.contains("$argon2id$") && dump.contains("access.send_code"));
    assert!(log.contains("access.sign_in"));
    for secret in &secrets {
        // PostgreSQL shows bytes as hexadecimal text.
        let bytes: String = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
        let end = secret.trim_start_matches("ecomminux_staff_");
        let end = end.trim_start_matches("ecomminux_step_");
        let end = end.trim_start_matches("device_");
        for text in [end, &bytes] {
            assert!(!dump.contains(text), "in the database");
            assert!(!log.contains(text), "in the log");
        }
    }
    // SQL statements at the lowest level have values of commands. Those lines are not ours.
    let ours: String = log
        .lines()
        .filter(|line| line.contains("ecomminux") || line.contains("access:"))
        .collect();
    assert!(!ours.is_empty());
    for personal in [ANNA, "ben@example.com", OWNER, "Colleague"] {
        assert!(!ours.contains(personal), "{personal}");
    }
    let audit = shop.texts("SELECT a::text FROM audit.entry a").await;
    assert!(audit.iter().all(|entry| !entry.contains("@example.com")));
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
