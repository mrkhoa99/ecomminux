//! Connections to the database end at any moment, as in a crash. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{selling_shop, shop};
use tokio::task::JoinHandle;

/// Ends connections that are in the middle of a command, until the callers are ready.
async fn with_crashes(db: &PgPool, callers: Vec<JoinHandle<()>>) {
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
}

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
    with_crashes(&db, callers).await;
    assert_eq!(shop.levels(&product).await, ["A 1 200", "B 1 400"]);
    let entries = "SELECT count(*) FROM inventory.stock_change";
    assert_eq!(shop.number(entries).await, 400);
    shop.check_history().await;
}

/// Each order is reserved twice, and every second one is released twice, each time until there is an answer.
#[sqlx::test]
async fn a_reservation_counts_once_after_a_crash(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    let (product, ids) = shop.product(&["A", "B"]).await;
    let levels: Vec<_> = ids.iter().map(|id| (id.as_str(), 1000, 0)).collect();
    shop.count("1", &levels).await;
    let callers: Vec<_> = (0..8)
        .map(|caller| {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                for number in 0..40 {
                    let order = caller * 100 + number;
                    let steps = if number % 2 == 0 { 2 } else { 4 };
                    for step in 0..steps {
                        let mut tries = 0;
                        loop {
                            let done = match step {
                                0 | 1 => {
                                    shop.reserve(order, 1, &[(&ids[1], 1), (&ids[0], 2)]).await
                                }
                                _ => shop.release(order).await,
                            };
                            match done {
                                Ok(()) => break,
                                // The second one ended while it was saved.
                                Err(CommandError::Temporary(_) | CommandError::UnknownResult) => {
                                    tries += 1
                                }
                                Err(other) => panic!("{other:?}"),
                            }
                            assert!(tries < 200);
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                    }
                }
            })
        })
        .collect();
    with_crashes(&db, callers).await;
    let held = "SELECT sum(reserved)::bigint FROM inventory.level";
    assert_eq!(shop.number(held).await, 160 * 3);
    assert_eq!(shop.reservations().await.len(), 160 * 2);
    assert_eq!(shop.levels(&product).await, ["A 1 1000", "B 1 1000"]);
    shop.check_reservations().await;
}
