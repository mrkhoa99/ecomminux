//! What the log says about a command. This test has its own file, because `tracing` shares settings
//! between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");

struct Greet(Result<&'static str, CommandError>);

impl Command for Greet {
    const NAME: &'static str = "customer.greet";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("SELECT $1")
            .bind(self.0.clone()?)
            .execute(tx.db())
            .await?;
        tx.nothing_to_record();
        Ok(())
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

impl Log {
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.0.lock().unwrap())).unwrap()
    }
}

#[sqlx::test]
async fn the_record_has_the_result_and_no_personal_data(db: PgPool) {
    /// PostgreSQL repeats the value in its message for both of these.
    struct Secret(&'static str);
    impl Command for Secret {
        const NAME: &'static str = "customer.secret";
        const ACCESS: Access = Access::Public;
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            sqlx::query(self.0)
                .bind("anna@example.com")
                .execute(tx.db())
                .await?;
            tx.nothing_to_record();
            Ok(())
        }
    }
    let registry = Registry::new(vec![]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);
    sqlx::raw_sql("CREATE TABLE email (email text CONSTRAINT email_once UNIQUE); INSERT INTO email VALUES ('anna@example.com')")
        .execute(&db)
        .await
        .unwrap();

    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    // The input is personal data here, and it must not be in any line.
    database
        .execute(&TEST, &Greet(Ok("anna@example.com")))
        .await
        .unwrap();
    let line = log.take();
    for part in [
        "command=\"customer.greet\"",
        "caller=\"system test\"",
        "duration_ms=",
        "attempts=1",
        "result=\"saved\"",
    ] {
        assert!(line.contains(part), "{line}");
    }
    assert!(!line.contains("anna"), "{line}");
    let refused = Greet(Err(CommandError::Conflict("on purpose")));
    database.execute(&TEST, &refused).await.unwrap_err();
    assert!(log.take().contains("result=\"conflict\""));

    for (sql, cause) in [
        (
            "INSERT INTO email VALUES ($1)",
            "database error 23505, constraint email_once",
        ),
        ("SELECT $1::text::uuid", "database error 22P02"),
        (
            "SELECT nothing FROM email WHERE email = $1",
            "database error 42703: column",
        ),
    ] {
        let error = database.execute(&TEST, &Secret(sql)).await.unwrap_err();
        let line = log.take();
        assert!(line.contains(cause) && line.contains("ERROR"), "{line}");
        assert!(!line.contains("anna"), "{line}");
        assert!(!format!("{error:?}").contains("anna"), "{error:?}");
    }

    let greet = Greet(Ok("anna"));
    let _ = tokio::time::timeout(Duration::ZERO, database.execute(&TEST, &greet)).await;
    assert!(log.take().contains("result=\"caller_left\""));
}
