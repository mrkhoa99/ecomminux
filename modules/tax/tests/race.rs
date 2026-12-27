//! SC-003: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::shop;

/// Each caller adds a class 10 times.
#[sqlx::test]
async fn no_accepted_change_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.country("FR", &[("standard", "1")]).await;
    let callers: Vec<_> = (0..10)
        .map(|_| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut saved = 0;
                while saved < 10 {
                    let (_, now) = shop.get("/countries/FR").await;
                    // The version counts the changes, and so does the class.
                    let mut rates = now["rates"].as_array().unwrap().clone();
                    let next = format!("c{}", rates.len());
                    rates.insert(0, json!({"class": next, "percent": "1"}));
                    if rates.len() > 60 {
                        rates.retain(|rate| rate["class"] == "standard");
                    }
                    let body = json!({"version": now["version"], "rates": rates});
                    match shop.put("/countries/FR", &body).await {
                        (200, _) => saved += 1,
                        (status, answer) => assert_eq!(status, 409, "{answer}"),
                    }
                }
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    let (_, now) = shop.get("/countries/FR").await;
    // One more with each change: after 59 changes there are 60, the next one leaves 1, and 40 more follow.
    let rates = now["rates"].as_array().unwrap().len();
    assert_eq!((rates, &now["version"]), (41, &json!("101")));
    assert_eq!(shop.changes().await.len(), 101);
}

#[sqlx::test]
async fn only_one_caller_is_the_first(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for (round, address) in ["/countries/FR", "/countries/BE", "/markets/1", "/markets/2"]
        .iter()
        .enumerate()
    {
        let callers: Vec<_> = (0..10)
            .map(|_| {
                let shop = Arc::clone(&shop);
                let body = if round < 2 {
                    json!({"rates": [{"class": "standard", "percent": "1"}]})
                } else {
                    json!({"prices_include_tax": true})
                };
                tokio::spawn(async move { shop.put(address, &body).await })
            })
            .collect();
        let mut saved = 0;
        for caller in callers {
            match caller.await.unwrap() {
                (200, _) => saved += 1,
                (status, answer) => assert_eq!(status, 409, "{answer}"),
            }
        }
        assert_eq!(saved, 1);
    }
}

/// Callers give the same products classes in different orders. Nobody waits for each other in a circle.
#[sqlx::test]
async fn classes_in_any_order(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.country("FR", &[("standard", "1"), ("a", "1"), ("b", "1")])
        .await;
    let mut ids = Vec::new();
    for n in 0..20 {
        ids.push(shop.sold(&format!("V{n}"), "").await.product);
    }
    let callers: Vec<_> = (0..10_usize)
        .map(|caller| {
            let (shop, mut ids) = (Arc::clone(&shop), ids.clone());
            ids.rotate_left(caller * 2);
            if caller % 2 == 0 {
                ids.reverse();
            }
            tokio::spawn(async move {
                let mut changed = 0;
                for round in 0..10 {
                    let class = ["standard", "a", "b"][(caller + round) % 3];
                    let some: Vec<_> = ids[round..].iter().map(String::as_str).collect();
                    let (status, answer) = shop.class(class, &some).await;
                    assert_eq!(status, 200, "{answer}");
                    changed += answer["changed"].as_u64().unwrap();
                }
                changed
            })
        })
        .collect();
    let mut changed = 0;
    for caller in callers {
        changed += caller.await.unwrap();
    }
    assert_eq!(shop.changes().await.len() as u64, changed + 1);
}
