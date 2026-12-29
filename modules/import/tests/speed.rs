//! Measurements, for a release build:
//! `cargo test --release -p import --test speed -- --ignored --nocapture --test-threads=1`

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod office;
mod support;

use std::convert::Infallible;
use std::process::Command as Program;
use std::time::Duration;

use axum::body::Body;
use futures_util::{StreamExt, stream};
use office::{AddQuick, Office};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ALL, PRODUCTS, TEST, erp, file, product, shop, shop_and_more};
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

/// SC-002. In turns, so that a slow moment of the computer meets both.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn an_import_is_as_fast_as_a_load(db: PgPool) {
    let shop = shop(&db).await;
    let (mut direct, mut background) = (Duration::ZERO, Duration::ZERO);
    for part in 0..6 {
        let lines = |first: u32| file(&(first..first + 3000).map(product).collect::<Vec<_>>());
        let begin = Instant::now();
        let answers = shop.load_directly(lines(part * 10_000)).await;
        direct += begin.elapsed();
        assert_eq!(answers.last().unwrap()["end"]["added"], 3000);
        let id = shop.start(lines(part * 10_000 + 5000)).await;
        let begin = Instant::now();
        shop.work().await;
        background += begin.elapsed();
        assert_eq!(shop.result(&id).await.1, [3000, 0, 0, 0]);
    }
    let more = background.as_secs_f64() / direct.as_secs_f64() * 100.0 - 100.0;
    println!("18,000 products each: load {direct:?}, import {background:?}, {more:.1}% more");
    assert!(more < 20.0);
}

/// In megabytes.
fn memory() -> u64 {
    let id = std::process::id().to_string();
    let output = Program::new("ps").args(["-o", "rss=", "-p", &id]).output();
    let text = String::from_utf8(output.unwrap().stdout).unwrap();
    text.trim().parse::<u64>().unwrap() / 1024
}

/// SC-003.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn a_large_file_needs_little_memory(db: PgPool) {
    let shop = shop(&db).await;
    // Never the whole file in memory, or its memory would be used again and hide what the import needs.
    let text = "x".repeat(49_000);
    let lines = stream::iter(0..20_000).map(move |number| {
        let mut product = product(number);
        product["description"] = json!(text);
        Ok::<_, Infallible>(format!("{product}\n"))
    });
    let file = shop.upload_body(Body::from_stream(lines)).await;
    let size = "SELECT size / 1024 / 1024 FROM kernel.file";
    println!("{} MB", shop.text(size).await);
    let body = json!({"load": PRODUCTS, "fields": erp(), "file": file});
    let id = shop.start_with(body).await;
    let before = memory();
    let (done, wait) = watch::channel(false);
    let watching = tokio::spawn(async move {
        let mut most = 0;
        while !*wait.borrow() {
            most = most.max(memory());
            sleep(Duration::from_millis(100)).await;
        }
        most
    });
    shop.work().await;
    done.send(true).unwrap();
    let most = watching.await.unwrap();
    assert_eq!(shop.result(&id).await.1, [20_000, 0, 0, 0]);
    println!("before {before} MB, at most {most} MB");
    assert!(most < before + 200);
}

/// SC-004.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn other_jobs_do_not_wait(db: PgPool) {
    let shop = shop_and_more(&db, ALL, || vec![Box::new(Office)]).await;
    let lines: Vec<_> = (0..50_000).map(|n| json!({"key": n.to_string()})).collect();
    for load in ["office.a", "office.b", "office.c"] {
        let file = shop.upload(file(&lines)).await;
        shop.start_with(json!({"load": load, "file": file})).await;
    }
    let (stop, stopped) = watch::channel(false);
    let worker = shop.worker();
    let work = async {
        worker.run(stopped).await;
    };
    let ask = async {
        sleep(Duration::from_secs(3)).await;
        let sql = "SELECT count(*) FROM import.import WHERE state = 'running' AND line > 0";
        assert_eq!(shop.text(sql).await, "3");
        let mut longest = Duration::ZERO;
        for _ in 0..20 {
            let begin = Instant::now();
            let id = shop.database.execute(&TEST, &AddQuick).await.unwrap();
            let left = format!("SELECT count(*) FROM kernel.job WHERE id = {id}");
            while shop.text(&left).await != "0" {
                sleep(Duration::from_millis(5)).await;
            }
            longest = longest.max(begin.elapsed());
        }
        stop.send(true).unwrap();
        longest
    };
    let ((), longest) = tokio::join!(work, ask);
    println!("a small job next to three imports: done after {longest:?} at most");
    assert!(longest < Duration::from_secs(5));
}
