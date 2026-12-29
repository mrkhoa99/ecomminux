//! Kills a real program during a command. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use access::AccessControl;
use audit::Audit;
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
    kill_during_a_command(&db, "command once").await;
    for _ in 0..2 {
        assert!(start(&db, "command once").wait().unwrap().success());
        assert_eq!(number(&db, COUNT).await, 2);
    }
}

const COUNT: &str = "SELECT count(*) FROM change";

async fn prepare(db: &PgPool) {
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Audit)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
}

async fn kill_during_a_command(db: &PgPool, project: &str) {
    prepare(db).await;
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
    assert_eq!(number(db, "SELECT count(*) FROM audit.entry").await, 0);
}

/// Two copies of a real program send commands without a break. Some commands are refused, fail or
/// repeat, and the copies are killed again and again.
#[sqlx::test]
async fn changes_and_audit_entries_match_after_many_kills(db: PgPool) {
    prepare(&db).await;
    sqlx::raw_sql("CREATE TABLE made (id bigint GENERATED ALWAYS AS IDENTITY)")
        .execute(&db)
        .await
        .unwrap();
    let ended = "SELECT count(*) FROM audit.entry WHERE command LIKE 'test.%'";
    let begin = Instant::now();
    let mut copies = [start(&db, "audit"), start(&db, "audit")];
    let mut kills = 0;
    while number(&db, ended).await < 1000 || kills < 20 {
        assert!(begin.elapsed() < Duration::from_secs(60));
        tokio::time::sleep(Duration::from_millis(100 + kills * 13 % 50)).await;
        let copy = &mut copies[usize::from(kills % 2 == 1)];
        copy.kill().unwrap();
        copy.wait().unwrap();
        *copy = start(&db, "audit");
        kills += 1;
    }
    for copy in &mut copies {
        copy.kill().unwrap();
        copy.wait().unwrap();
    }
    // PostgreSQL may still finish the last command of a killed copy.
    let open = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()
        AND pid <> pg_backend_pid() AND application_name = 'audit test'";
    while number(&db, open).await > 0 {
        assert!(begin.elapsed() < Duration::from_secs(80));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Each change has exactly one entry, and no entry has a change that was not saved.
    let different = "SELECT count(*) FROM (
            SELECT id FROM made) m
        FULL JOIN (
            SELECT c.record_id AS id, count(*) AS entries, min(a.result) AS result
            FROM audit.entry a JOIN audit.entry_change c ON c.entry_id = a.id
            WHERE c.kind = 'test.made' GROUP BY c.record_id) e USING (id)
        WHERE m.id IS NULL OR e.entries IS DISTINCT FROM 1 OR e.result <> 'saved'";
    assert_eq!(number(&db, different).await, 0);
    let wrong = "SELECT count(*) FROM audit.entry a WHERE changes <>
        (SELECT count(*) FROM audit.entry_change WHERE entry_id = a.id)
        OR (command = 'test.make' AND (result = 'saved') <> (changes = 1))";
    assert_eq!(number(&db, wrong).await, 0);
    // Every kind of result really happened.
    for result in ["saved", "repeated", "conflict", "not_allowed"] {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.entry WHERE result = $1")
            .bind(result)
            .fetch_one(&db)
            .await
            .unwrap();
        assert!(count >= 50, "{result}: {count}");
    }
}
