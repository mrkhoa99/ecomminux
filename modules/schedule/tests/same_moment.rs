//! Two things at the same moment. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{ASK, REPORT, Shop, look, shop};

/// Somebody else has changed something and saves it only when a worker already waits for it.
async fn while_a_worker_looks(shop: &Shop, change: &str) {
    let mut other = shop.db.begin().await.unwrap();
    let change = AssertSqlSafe(change.to_owned());
    sqlx::raw_sql(change).execute(&mut *other).await.unwrap();
    let save = async {
        let waits = "SELECT EXISTS (SELECT FROM pg_locks WHERE NOT granted
             AND pid IN (SELECT pid FROM pg_stat_activity WHERE datname = current_database()))";
        for _ in 0..100 {
            if shop.text(waits).await == "true" {
                other.commit().await.unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no worker waits");
    };
    tokio::join!(save, look(&shop.registry, &shop.database));
}

#[sqlx::test(migrations = false)]
async fn another_worker_was_faster(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    // The other one has moved the time, or staff have switched it off.
    for change in ["next_at = next_at + interval '4 days'", "enabled = false"] {
        shop.due(REPORT).await;
        let sql = format!("UPDATE schedule.schedule SET {change} WHERE name = '{REPORT}'");
        while_a_worker_looks(&shop, &sql).await;
        assert_eq!(shop.runs(REPORT).await.len(), 0, "{change}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_run_ends_while_the_next_one_begins(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(REPORT).await;
    shop.look().await;
    shop.due(REPORT).await;
    let ends = "DELETE FROM kernel.job;
        UPDATE schedule.run SET state = 'done', ended_at = now()";
    while_a_worker_looks(&shop, ends).await;
    let runs = shop.runs(REPORT).await;
    let states: Vec<_> = runs
        .iter()
        .map(|run| run["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["waiting", "done"]);
}

#[sqlx::test(migrations = false)]
async fn the_time_zone_changes_while_a_schedule_is_new(db: PgPool) {
    let shop = shop(&db).await;
    let change = "UPDATE schedule.time_zone SET name = 'Asia/Tokyo'";
    while_a_worker_looks(&shop, change).await;
    let next = shop.shown(REPORT).await["next_at"].clone();
    assert!(next.as_str().unwrap().contains("T19:30:00"), "{next}");
}

#[sqlx::test(migrations = false)]
async fn one_that_fails_does_not_stop_the_others(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    // It breaks each one in turn, so that one of them is the first.
    let all = shop.get("/schedules").await.1;
    for broken in all["schedules"].as_array().unwrap() {
        let broken = broken["name"].as_str().unwrap();
        shop.sql(&format!(
            "DELETE FROM kernel.job; DELETE FROM schedule.run;
             ALTER TABLE schedule.run DROP CONSTRAINT IF EXISTS broken;
             ALTER TABLE schedule.run ADD CONSTRAINT broken CHECK (name <> '{broken}');
             UPDATE schedule.schedule SET next_at = now()"
        ))
        .await;
        let round = &shop.registry.rounds()[0];
        assert!(round.run(&shop.database).await.is_err());
        let count = "SELECT count(*) FROM schedule.run";
        assert_eq!(shop.text(count).await, "6", "{broken}");
    }
    shop.sql("ALTER TABLE schedule.run DROP CONSTRAINT broken")
        .await;
    // It is still due.
    shop.look().await;
    let count = "SELECT count(*) FROM schedule.run";
    assert_eq!(shop.text(count).await, "7");
    assert_eq!(shop.runs(ASK).await.len(), 1);
}
