//! Kills a real program during a command. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::ConnectOptions;
use sqlx::postgres::PgPool;

fn start(db: &PgPool, project: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_start-tests"))
        .env("TEST_PROJECT", project)
        .env(
            "DATABASE_URL",
            db.connect_options().to_url_lossy().to_string(),
        )
        .spawn()
        .unwrap()
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn a_program_killed_during_a_command_saves_nothing(db: PgPool) {
    kill_during_a_command(&db, "command").await;
    // The same command saves both changes when nobody stops it.
    assert!(start(&db, "command").wait().unwrap().success());
    assert_eq!(number(&db, COUNT).await, 2);
}

#[sqlx::test]
async fn a_request_sent_again_after_a_kill_has_one_effect(db: PgPool) {
    let registry = Registry::new(vec![]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    kill_during_a_command(&db, "command once").await;
    for _ in 0..2 {
        assert!(start(&db, "command once").wait().unwrap().success());
        assert_eq!(number(&db, COUNT).await, 2);
    }
}

const COUNT: &str = "SELECT count(*) FROM change";

async fn kill_during_a_command(db: &PgPool, project: &str) {
    sqlx::raw_sql("CREATE TABLE change (id bigint GENERATED ALWAYS AS IDENTITY)")
        .execute(db)
        .await
        .unwrap();
    let mut program = start(db, project);
    // The first change is made, and the command waits with an open transaction.
    let open = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()
        AND state = 'idle in transaction' AND query LIKE 'INSERT INTO change%'";
    let begin = Instant::now();
    while number(db, open).await == 0 {
        assert!(begin.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    program.kill().unwrap();
    program.wait().unwrap();
    while number(db, open).await > 0 {
        assert!(begin.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(number(db, COUNT).await, 0);
}
