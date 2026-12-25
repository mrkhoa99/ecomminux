//! A project whose modules are chosen by the environment variable `TEST_PROJECT`. With the value
//! `command` or `command once`, it runs one slow command instead.

use std::process::ExitCode;
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx};
use ecomminux_kernel::{Migrator, Module};
use sqlx::migrate::{Migration, MigrationType};
use sqlx::{AssertSqlSafe, SqlSafeStr};

struct Sample {
    name: &'static str,
    needs: &'static [&'static str],
    sql: &'static str,
}

impl Module for Sample {
    fn name(&self) -> &'static str {
        self.name
    }
    fn needs(&self) -> &'static [&'static str] {
        self.needs
    }
    fn migrations(&self) -> Option<Migrator> {
        let sql = AssertSqlSafe(self.sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

/// Makes one change, waits, and makes another.
#[derive(serde::Serialize)]
struct TwoChanges;

impl Command for TwoChanges {
    const NAME: &'static str = "test.two_changes";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for wait in [2, 0] {
            sqlx::raw_sql("INSERT INTO change DEFAULT VALUES")
                .execute(tx.db())
                .await?;
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
        tx.nothing_to_record();
        Ok(())
    }
}

/// With `once`, the command has a retry key that is always the same.
fn run_command(once: bool) -> ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let result = runtime.block_on(async {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let database = Database::new(url.parse().expect("a valid DATABASE_URL"));
        let caller = Caller::system("test");
        if once {
            let key = RetryKey::new("always the same")?;
            database.execute_once(&caller, &key, &TwoChanges).await?;
            return Ok(());
        }
        database.execute(&caller, &TwoChanges).await
    });
    ExitCode::from(u8::from(result.is_err()))
}

fn main() -> ExitCode {
    match std::env::var("TEST_PROJECT").as_deref() {
        Ok("command") => return run_command(false),
        Ok("command once") => return run_command(true),
        _ => {}
    }
    let first = |sql| Sample {
        name: "first",
        needs: &[],
        sql,
    };
    let second = Sample {
        name: "second",
        needs: &["first"],
        sql: "CREATE TABLE item (id bigint); INSERT INTO item SELECT id FROM first.item;",
    };
    let fast = "CREATE TABLE item (id bigint); INSERT INTO item VALUES (1);";
    // Same text and checksum at every start. It is slow only while the table `slow` exists.
    let slow = "CREATE TABLE item (id bigint); INSERT INTO item VALUES (1);
        SELECT pg_sleep(CASE WHEN to_regclass('public.slow') IS NULL THEN 0 ELSE 3 END);";
    let modules = match std::env::var("TEST_PROJECT").as_deref() {
        Ok("missing") => vec![second],
        Ok("failing") => vec![first("CREATE TABLE item (id bigint); SELECT 1 / 0;")],
        Ok("slow") => vec![second, first(slow)],
        _ => vec![second, first(fast)],
    };
    ecomminux_cli::run(modules.into_iter().map(|m| Box::new(m) as _).collect())
}
