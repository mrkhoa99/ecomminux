//! SC-002. Run it with `--release -- --ignored --nocapture`, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::time::Duration;

use ecomminux_kernel::cache::{Answer, Cache};
use ecomminux_kernel::command::Database;
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::postgres::PgPool;
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep};

const ANSWERS: usize = 100_000;

#[sqlx::test]
#[ignore = "it measures"]
async fn a_kept_answer_is_there_at_once(db: PgPool) {
    let registry = Registry::new(Vec::new()).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let cache = Cache::new(1_000_000_000);
    let database = Database::new((*options).clone(), &registry).with_cache(cache.clone());
    let following = tokio::spawn({
        let (cache, database) = (cache.clone(), database.clone());
        async move { cache.follow(&database).await }
    });
    while !cache.status().works {
        sleep(Duration::from_millis(5)).await;
    }
    for n in 0..ANSWERS {
        ask(&database, n).await;
    }
    println!("{:?}", cache.status());
    assert_eq!(cache.status().answers, ANSWERS);
    let mut work = JoinSet::new();
    for start in 0..8 {
        let database = database.clone();
        work.spawn(async move {
            let mut times = Vec::new();
            for turn in 0..50_000 {
                let begin = Instant::now();
                ask(&database, (start * 12_345 + turn * 7) % ANSWERS).await;
                times.push(begin.elapsed());
                if turn % 100 == 0 {
                    tokio::task::yield_now().await;
                }
            }
            times
        });
    }
    // Meanwhile, 200 clears in a second, each with 10 answers.
    let sql = "INSERT INTO kernel.cache_clear (tags) SELECT ARRAY['tag:' || n] FROM generate_series(1, 200) n";
    sqlx::query(sql).execute(&db).await.unwrap();
    let mut times = work.join_all().await.concat();
    times.sort_unstable();
    let at = |part: usize| times[times.len() * part / 1000];
    println!("half {:?}, 99% {:?}, 99.9% {:?}", at(500), at(990), at(999));
    println!("{:?}", cache.status());
    assert!(at(990) < Duration::from_millis(1));
    following.abort();
}

async fn ask(database: &Database, n: usize) {
    let name = format!("answer:{n}");
    let body = database.cached(&name, || async {
        Ok(Answer {
            good_for: None,
            body: vec![7; 5000],
            tags: vec![
                format!("tag:{}", n / 10),
                format!("own:{n}"),
                "all".to_owned(),
            ],
        })
    });
    assert_eq!(body.await.unwrap().len(), 5000);
}
