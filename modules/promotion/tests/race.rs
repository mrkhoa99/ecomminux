//! SC-003: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, shop};

#[sqlx::test]
async fn no_accepted_change_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.add("Sale", json!({"amount": euro("1")})).await;
    let callers: Vec<_> = (0..10)
        .map(|_| {
            let (shop, id) = (Arc::clone(&shop), id.clone());
            tokio::spawn(async move {
                let mut saved = 0;
                while saved < 10 {
                    let (_, now) = shop.get(&format!("/promotions/{id}")).await;
                    let text = |value: &Value| value.as_str().unwrap().to_owned();
                    let amount = text(&now["amount"]["amount"]);
                    let amount: i64 = amount.strip_suffix(".00").unwrap().parse().unwrap();
                    let next = json!({"version": now["version"], "name": "Sale",
                        "amount": euro(&(amount + 1).to_string())});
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
    let (_, now) = shop.get(&format!("/promotions/{id}")).await;
    assert_eq!(
        (&now["amount"], &now["version"]),
        (&euro("101.00"), &json!("101"))
    );
    assert_eq!(shop.changes().await.len(), 101);
}
