//! Connections to the database end at any moment, as in a crash. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::shop;

/// Each caller sends every request until it has two answers, as if the first one was lost. A change is saved with its history or not
/// at all, and counts once.
#[sqlx::test]
async fn a_change_counts_once_after_a_crash(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (product, ids) = shop.product(&["A", "B", "C"]).await;
    let callers: Vec<_> = (0..8)
        .map(|caller| {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                let changes =
                    json!([{"variant": ids[0], "change": 1}, {"variant": ids[1], "change": 2}]);
                let body = json!({"changes": changes, "reason": "received"}).to_string();
                for number in 0..25 {
                    let retry_key = format!("caller-{caller}-{number}");
                    let (address, kind) = ("/locations/1/changes", "application/json");
                    let (mut answers, mut tries) = (Vec::new(), 0);
                    while answers.len() < 2 {
                        let key = Some(retry_key.as_str());
                        let sent =
                            shop.request(&shop.key, "POST", address, kind, key, body.clone());
                        let (status, answer) = sent.await;
                        if status == 200 {
                            answers.push(answer);
                            continue;
                        }
                        assert!(status >= 500 || status == 409, "{status} {answer}");
                        tries += 1;
                        assert!(tries < 200, "{status} {answer}");
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    assert_eq!(answers[0], answers[1]);
                }
            })
        })
        .collect();
    let ended = Arc::new(AtomicI64::new(0));
    let crashes = {
        let (db, ended) = (db.clone(), Arc::clone(&ended));
        tokio::spawn(async move {
            let mut own = db.acquire().await.unwrap();
            // One that is in the middle of a command.
            let sql = "SELECT count(pg_terminate_backend(pid)) FROM (
                     SELECT pid FROM pg_stat_activity
                     WHERE datname = current_database() AND pid <> pg_backend_pid()
                         AND backend_type = 'client backend' AND xact_start IS NOT NULL
                     ORDER BY random() LIMIT 1
                 ) one";
            loop {
                let one = sqlx::query_scalar(sql).fetch_one(&mut *own);
                ended.fetch_add(one.await.unwrap(), Ordering::Relaxed);
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
    };
    for caller in callers {
        caller.await.unwrap();
    }
    crashes.abort();
    assert!(crashes.await.unwrap_err().is_cancelled());
    let ended = ended.load(Ordering::Relaxed);
    assert!(ended >= 10, "{ended}");
    assert_eq!(shop.levels(&product).await, ["A 1 200", "B 1 400"]);
    let entries = "SELECT count(*) FROM inventory.stock_change";
    assert_eq!(shop.number(entries).await, 400);
    shop.check_history().await;
}
