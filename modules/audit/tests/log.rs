//! What must be in the log but not in the audit record, and the other way around. This test has its
//! own file, because `tracing` shares settings between the tests of one program. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use access::api::{AddApp, CancelKey, CreateKey};
use audit::Audit;
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, RetryKey, Tx};
use ecomminux_kernel::{Registry, Status, set_up};
use serde::Serialize;
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");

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

impl Log {
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.0.lock().unwrap())).unwrap()
    }
}

const SECRET: &str = "anna@example.com";

/// The input is personal data, and PostgreSQL repeats it in its error messages.
#[derive(Clone, Serialize)]
struct Greet {
    email: String,
    sql: &'static str,
}

impl Command for Greet {
    const NAME: &'static str = "customer.greet";
    const ACCESS: Access = Access::Public;
    type Output = String;
    fn validate(&self, problems: &mut Problems) {
        problems.check(!self.sql.is_empty(), "sql", "missing", "Enter a text");
    }
    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        sqlx::query(self.sql)
            .bind(&self.email)
            .execute(tx.db())
            .await?;
        tx.record("customer.customer", 1, "greeted");
        Ok(self.email.clone())
    }
}

fn greet(sql: &'static str) -> Greet {
    let email = SECRET.to_owned();
    Greet { email, sql }
}

async fn entries(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit.entry")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_log_has_what_the_audit_record_cannot_have(db: PgPool) {
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Audit)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);

    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    // No kind of ending puts the input into the record.
    let key = RetryKey::new("a").unwrap();
    for _ in 0..2 {
        let work = greet("SELECT $1");
        database.execute_once(&TEST, &key, &work).await.unwrap();
    }
    for sql in ["", "SELECT $1::text::uuid", "SELECT nothing($1)"] {
        database.execute(&TEST, &greet(sql)).await.unwrap_err();
    }
    assert_eq!(entries(&db).await, 5);
    let record: String = sqlx::query_scalar(
        "SELECT string_agg(a::text, ' ') || (SELECT string_agg(c::text, ' ')
         FROM audit.entry_change c) FROM audit.entry a",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(record.contains("customer.greet") && record.contains("greeted"));
    assert!(!record.contains("anna"), "{record}");
    assert!(!log.take().contains("anna"));

    // A visitor's failure is only in the log.
    let visitor = Caller::visitor("v1");
    database.execute(&visitor, &greet("")).await.unwrap_err();
    let line = log.take();
    let has = |line: &str, parts: &[&str]| {
        for part in parts {
            assert!(line.contains(part), "{part}: {line}");
        }
    };
    has(
        &line,
        &["caller=\"visitor v1\"", "result=\"invalid_input\""],
    );

    // So is a caller that leaves before there is a result.
    let work = greet("SELECT pg_sleep(60), $1");
    let work = database.execute(&TEST, &work);
    tokio::time::timeout(Duration::from_millis(200), work)
        .await
        .unwrap_err();
    has(
        &log.take(),
        &["caller=\"system test\"", "result=\"caller_left\""],
    );
    assert_eq!(entries(&db).await, 5);

    // And a key that is unknown or cancelled, without its secret text.
    let name = "Stock".to_owned();
    let caller = database.execute(&TEST, &AddApp { name }).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    let cancel = CancelKey { key: key.id() };
    database.execute(&TEST, &cancel).await.unwrap();
    let before = entries(&db).await;
    log.take();
    database.caller_of(key.reveal()).await.unwrap_err();
    let line = log.take();
    let id = format!("key={}", key.id());
    has(&line, &[&format!("caller=\"app {caller}\""), &id]);
    assert!(!line.contains(key.reveal()), "{line}");
    database.caller_of("ecomminux_wrong").await.unwrap_err();
    let line = log.take();
    has(&line, &["an unknown access key"]);
    assert!(!line.contains("ecomminux_wrong"), "{line}");
    assert_eq!(entries(&db).await, before);

    // The entry of a failure cannot be saved. The caller gets the first error, and the log has both.
    sqlx::raw_sql("ALTER TABLE audit.entry ADD CHECK (result <> 'invalid_input')")
        .execute(&db)
        .await
        .unwrap_err();
    sqlx::raw_sql("ALTER TABLE audit.entry ADD CHECK (result <> 'invalid_input') NOT VALID")
        .execute(&db)
        .await
        .unwrap();
    let error = database.execute(&TEST, &greet("")).await.unwrap_err();
    assert_eq!(error.kind(), "invalid_input");
    has(
        &log.take(),
        &[
            "no audit entry",
            "customer.greet",
            "caller=\"system test\"",
            "result=\"invalid_input\"",
            "database error 23514",
        ],
    );
    assert_eq!(entries(&db).await, before);
}
