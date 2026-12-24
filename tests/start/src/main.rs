//! A project whose modules are chosen by the environment variable `TEST_PROJECT`.

use std::process::ExitCode;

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

fn main() -> ExitCode {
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
