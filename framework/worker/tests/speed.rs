//! Measures the time goals of the spec. Run it with
//! `cargo test --release -p ecomminux-worker --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::{How, Running, project};

#[sqlx::test]
#[ignore = "a measurement"]
async fn many_waiting_jobs_are_no_problem(db: PgPool) {
    let project = project(&db).await;
    let command = async || {
        let mut times = Vec::new();
        for _ in 0..1000 {
            let begin = Instant::now();
            project.make("a", How::Finish).await;
            times.push(begin.elapsed());
        }
        times.sort();
        (times[500], times[990])
    };
    println!("a command that adds a job: {:?}", command().await);
    project
        .sql(
            r#"INSERT INTO kernel.job (kind, input)
               SELECT 'shop.quick', '{"name": "a", "wait_ms": 0}' FROM generate_series(1, 100000);
               INSERT INTO kernel.job (kind, input, state)
               SELECT 'shop.make', '1', 'given_up' FROM generate_series(1, 100000);
               ANALYZE kernel.job"#,
        )
        .await;
    println!(
        "the same with 200,000 jobs in the table: {:?}",
        command().await
    );
    let mut times = Vec::new();
    let kinds = [("shop.make", 2), ("shop.quick", 4)];
    for _ in 0..200 {
        let begin = Instant::now();
        let keep = Duration::from_secs(60);
        let jobs = project.database.take_jobs(&kinds, keep).await.unwrap();
        assert!(jobs.len() >= 4);
        times.push(begin.elapsed());
    }
    times.sort();
    println!(
        "find the next jobs: middle {:?}, slowest {:?}",
        times[100], times[199]
    );
    let begin = Instant::now();
    project.database.jobs().await.unwrap();
    println!("count them for the operator: {:?}", begin.elapsed());
    let worker = Running::start(project.worker());
    println!(
        "the same command while a worker is busy: {:?}",
        command().await
    );
    let begin = Instant::now();
    let results = "SELECT count(*) FROM shop.result";
    let before = project.number(results).await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    let done = project.number(results).await - before;
    println!("{done} small jobs in {:?}", begin.elapsed());
    drop(worker);
}
