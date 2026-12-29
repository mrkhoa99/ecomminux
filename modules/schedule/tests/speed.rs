//! Measures the time goal of the spec. Run it with
//! `cargo test --release -p schedule --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::shop;

/// SC-003.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn staff_read_a_long_log(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    // 25 schedules of every minute, and one in 10,000 has failed.
    shop.sql(
        "INSERT INTO schedule.run (name, job_id, by_hand, planned_at, state, ended_at)
         SELECT CASE WHEN n % 25 = 0 THEN 'office.ask' ELSE 'office.job' || n % 25 END, -n, false,
             now() - interval '30 days' + n * interval '2.5 seconds',
             CASE WHEN n % 10000 = 0 THEN 'failed' ELSE 'done' END, now()
         FROM generate_series(1, 1000000) n;
         ANALYZE schedule.run",
    )
    .await;
    for address in [
        "/runs",
        "/runs?name=office.ask",
        "/runs?name=office.unknown",
        "/runs?state=failed",
        "/runs?name=office.job1&state=failed",
        "/schedules",
    ] {
        let mut slowest = Duration::ZERO;
        for _ in 0..50 {
            let start = Instant::now();
            assert_eq!(shop.get(address).await.0, 200);
            slowest = slowest.max(start.elapsed());
        }
        println!("{address}: {slowest:?} at most");
        assert!(slowest < Duration::from_millis(50), "{address}");
    }
}
