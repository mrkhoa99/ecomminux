//! Workers that end in the middle. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{file, product, registry, shop};
use tokio::time::{sleep, timeout};

/// The lines of a file with mistakes in it: 30 are repeated keys, and 20 have no name.
fn lines() -> Vec<u8> {
    let mut lines: Vec<_> = (0..300).map(product).collect();
    for number in 0..30 {
        lines.push(product(number * 10));
    }
    for number in 0..20 {
        lines.push(json!({"key": format!("B-{number}")}));
    }
    file(&lines)
}

/// SC-001: the worker is stopped at any moment, again and again, and nothing is counted twice or lost.
async fn five_rounds(db: PgPool, first: u64) {
    let shop = shop(&db).await;
    let mut ends = 0;
    for round in first..first + 5 {
        let id = shop.start(lines()).await;
        let mut attempt = 0;
        while shop.result(&id).await.0 == "running" {
            // The pauses grow, so that a slow computer gets further too. Dropping everything is like a program that is killed: nothing more is done or written.
            let pause = Duration::from_millis(20 + (round * 37) % 150 + attempt * 40);
            let worker = shop.worker();
            if timeout(pause, worker.run_waiting_jobs()).await.is_err() {
                ends += 1;
            }
            attempt += 1;
            // Another worker takes the job. Many crashes are not the subject here.
            sleep(Duration::from_millis(20)).await;
            shop.sql("UPDATE kernel.job SET state = 'waiting', next_at = now(), attempts = 0")
                .await;
        }
        let expected = ("done".to_owned(), [300, 0, 0, 50]);
        assert_eq!(shop.result(&id).await, expected, "round {round}");
        assert_eq!(shop.import(&id).await["line"], 350);
        let count = "SELECT count(*) FROM catalog.product";
        assert_eq!(shop.text(count).await, "300");
        let count = "SELECT count(*) FROM import.fresh";
        assert_eq!(shop.text(count).await, "0");
        let codes = "SELECT string_agg(code || ' ' || count, ', ' ORDER BY code)
             FROM (SELECT code, count(*) FROM import.refused GROUP BY code) all_codes";
        assert_eq!(shop.text(codes).await, "invalid_input 20, repeated_key 30");
        shop.sql("DELETE FROM import.import; TRUNCATE catalog.product CASCADE")
            .await;
    }
    assert!(ends >= 5, "only {ends}");
}

// Four parts, because they can run at the same time.

#[sqlx::test(migrations = false)]
async fn a_worker_can_end_at_any_moment_1(db: PgPool) {
    five_rounds(db, 0).await;
}

#[sqlx::test(migrations = false)]
async fn a_worker_can_end_at_any_moment_2(db: PgPool) {
    five_rounds(db, 5).await;
}

#[sqlx::test(migrations = false)]
async fn a_worker_can_end_at_any_moment_3(db: PgPool) {
    five_rounds(db, 10).await;
}

#[sqlx::test(migrations = false)]
async fn a_worker_can_end_at_any_moment_4(db: PgPool) {
    five_rounds(db, 15).await;
}

#[sqlx::test(migrations = false)]
async fn an_import_without_a_job_ends(db: PgPool) {
    let shop = shop(&db).await;
    let lost = shop.start(file(&[product(1)])).await;
    let next = shop.start(file(&[product(2)])).await;
    let look = async || {
        for round in registry().rounds() {
            if round.name() == "import.look" {
                round.run(&shop.database).await.unwrap();
            }
        }
    };
    let quiet =
        "UPDATE import.import SET moved_at = now() - interval '4 hours' WHERE state = 'running'";
    // One that still has its job goes on.
    shop.sql(quiet).await;
    look().await;
    assert_eq!(shop.result(&lost).await.0, "running");
    shop.sql("DELETE FROM kernel.job").await;
    shop.sql("UPDATE import.import SET moved_at = now() WHERE state = 'running'")
        .await;
    look().await;
    assert_eq!(shop.result(&lost).await.0, "running");
    shop.sql(quiet).await;
    look().await;
    let import = shop.import(&lost).await;
    assert_eq!(import["code"], "lost", "{import}");
    shop.work().await;
    assert_eq!(shop.result(&next).await.0, "done");
    // One that waits, although nothing is active any more.
    let ended = shop.start(file(&[product(3)])).await;
    let next = shop.start(file(&[product(4)])).await;
    shop.sql(&format!(
        "UPDATE import.import SET state = 'failed', ended_at = now() WHERE id = {ended}"
    ))
    .await;
    look().await;
    shop.work().await;
    assert_eq!(shop.result(&next).await.0, "done");
}

/// A worker that was away for too long still works, while another one has the job already.
#[sqlx::test(migrations = false)]
async fn two_workers_do_not_count_twice(db: PgPool) {
    let shop = shop(&db).await;
    for round in 0_u64..4 {
        let id = shop.start(lines()).await;
        let (first, second) = (shop.worker(), shop.worker());
        let late = async {
            sleep(Duration::from_millis(100 + round * 60)).await;
            shop.sql("UPDATE kernel.job SET state = 'waiting', next_at = now()")
                .await;
            second.run_waiting_jobs().await
        };
        tokio::join!(first.run_waiting_jobs(), late);
        while shop.result(&id).await.0 == "running" {
            shop.no_pause().await;
            shop.work().await;
        }
        let expected = ("done".to_owned(), [300, 0, 0, 50]);
        assert_eq!(shop.result(&id).await, expected, "round {round}");
        shop.sql("DELETE FROM import.import; TRUNCATE catalog.product CASCADE")
            .await;
    }
}

#[sqlx::test(migrations = false)]
async fn the_last_attempt_says_why(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.start(file(&[product(1)])).await;
    shop.remove_files();
    shop.work().await;
    assert_eq!(shop.result(&id).await.0, "running");
    shop.sql("UPDATE kernel.job SET attempts = 9").await;
    shop.no_pause().await;
    shop.work().await;
    let import = shop.import(&id).await;
    assert_eq!(import["state"], "failed", "{import}");
    assert!(import["code"].is_string(), "{import}");
    let sql = "SELECT count(*) FROM kernel.job";
    assert_eq!(shop.text(sql).await, "0");
}
