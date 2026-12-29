//! Access keys must not be in the database or the log. This test has its own file, because `tracing`
//! shares settings between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::io::Write;
use std::sync::{Arc, Mutex};

use access::api::{AddApp, CancelKey, CreateKey};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tracing_subscriber::filter::LevelFilter;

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

/// Every row of every table, as text.
async fn dump(db: &PgPool) -> String {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema')",
    )
    .fetch_all(db)
    .await
    .unwrap();
    let mut dump = String::new();
    for table in tables {
        let sql = AssertSqlSafe(format!("SELECT row::text FROM {table} row"));
        let rows: Vec<String> = sqlx::query_scalar(sql).fetch_all(db).await.unwrap();
        dump += &format!("{table}\n{}\n", rows.join("\n"));
    }
    dump
}

#[sqlx::test(migrations = false)]
async fn a_key_is_in_neither_the_database_nor_the_log(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    // Everything, also what sqlx says about each query.
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(LevelFilter::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let registry = Registry::new(vec![Box::new(AccessControl)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);
    let name = "Stock".to_owned();
    let caller = database.execute(&TEST, &AddApp { name }).await.unwrap();
    let mut keys = Vec::new();
    for round in 0..5 {
        let create = CreateKey { caller, days: None };
        let key = database.execute(&TEST, &create).await.unwrap();
        tracing::info!(?key, "a careless log line");
        let app = database.caller_of(key.reveal()).await.unwrap();
        database
            .check(&app, &access::api::MANAGE)
            .await
            .unwrap_err();
        if round > 0 {
            let cancel = CancelKey { key: key.id() };
            database.execute(&TEST, &cancel).await.unwrap();
            database.caller_of(key.reveal()).await.unwrap_err();
        }
        keys.push(key);
    }

    let dump = dump(&db).await;
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // The search looks in the right places.
    assert!(dump.contains("access.access_key") && dump.contains("Stock"));
    assert!(log.contains("INSERT INTO access.access_key") && log.contains("a careless log line"));
    for key in keys {
        // PostgreSQL shows bytes as hexadecimal text, so this also finds the random bytes themselves.
        let secret = &key.reveal()["ecomminux_".len()..];
        let as_bytes: String = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
        for text in [secret, &as_bytes] {
            assert!(!dump.contains(text), "a key is in the database");
            assert!(!log.contains(text), "a key is in the log");
        }
    }
}
