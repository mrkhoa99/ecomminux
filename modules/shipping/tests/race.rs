//! SC-003: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, mistakes, shop};

#[sqlx::test]
async fn no_accepted_change_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop
        .add("standard", json!({"rates": [{"price": euro("1")}]}))
        .await;
    let callers: Vec<_> = (0..10)
        .map(|_| {
            let (shop, id) = (Arc::clone(&shop), id.clone());
            tokio::spawn(async move {
                let mut saved = 0;
                while saved < 10 {
                    let (_, now) = shop.get(&format!("/methods/{id}")).await;
                    let price = now["rates"][0]["price"]["amount"].as_str().unwrap();
                    let price: i64 = price.strip_suffix(".00").unwrap().parse().unwrap();
                    let next = json!({"version": now["version"], "name": "standard",
                        "rates": [{"price": euro(&(price + 1).to_string())}]});
                    match shop.put(&id, &next).await {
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
    let (_, now) = shop.get(&format!("/methods/{id}")).await;
    let price = &now["rates"][0]["price"];
    assert_eq!((price, &now["version"]), (&euro("101.00"), &json!("101")));
    assert_eq!(shop.changes().await.len(), 101);
}

#[sqlx::test]
async fn a_code_is_there_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for round in 0..10 {
        let callers: Vec<_> = (0..10)
            .map(|_| {
                let shop = Arc::clone(&shop);
                let method = json!({"market": "1", "code": format!("m{round}"), "name": "M",
                    "rates": [{"price": euro("1")}]});
                tokio::spawn(async move { shop.post(&method).await })
            })
            .collect();
        let mut saved = 0;
        for caller in callers {
            match caller.await.unwrap() {
                (200, _) => saved += 1,
                (_, answer) => assert_eq!(mistakes(&answer), ["code taken"]),
            }
        }
        assert_eq!(saved, 1);
    }
}

/// Callers set and take away the same weights in different orders. Nobody waits for each other in a circle.
#[sqlx::test]
async fn weights_in_any_order(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut ids = Vec::new();
    for n in 0..20 {
        ids.push(shop.variant(&format!("V{n}"), "").await);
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
                    let weight = |(n, id): (usize, &String)| {
                        let grams = ((n + round) % 3 > 0).then_some(1 + caller * 10 + round);
                        json!({"variant": id, "grams": grams})
                    };
                    let weights: Vec<Value> = ids.iter().enumerate().map(weight).collect();
                    let body = json!({"weights": weights});
                    let (status, answer) =
                        shop.send(&shop.key, "PUT", "/weights", Some(&body)).await;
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
    assert_eq!(shop.changes().await.len() as u64, changed);
}
