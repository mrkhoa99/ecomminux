//! SC-002: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use ecomminux_kernel::command::CommandError;
use sqlx::postgres::PgPool;
use support::Fault::HoldAfter;
use support::{new, shop};
use tokio::task::JoinSet;

#[sqlx::test]
async fn one_caller_asks_the_provider(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for round in 0..20 {
        let id = shop.buy(new(&format!("a/{round}"), "ok")).await.unwrap();
        shop.bank.fail(&[HoldAfter]);
        let mut callers = JoinSet::new();
        for _ in 0..20 {
            let shop = Arc::clone(&shop);
            callers.spawn(async move { shop.state(id).await });
        }
        // The others do not wait for the provider.
        for _ in 0..19 {
            assert_eq!(callers.join_next().await.unwrap().unwrap(), "sent");
        }
        shop.bank.release.add_permits(1);
        assert_eq!(callers.join_next().await.unwrap().unwrap(), "approved");
        assert_eq!(shop.bank.requests(), "pay");
    }
}

#[sqlx::test]
async fn one_caller_starts_a_payment(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for round in 0..20 {
        let mut callers = JoinSet::new();
        for _ in 0..20 {
            let shop = Arc::clone(&shop);
            callers.spawn(async move { shop.buy(new(&format!("a/{round}"), "ok")).await });
        }
        let mut started = 0;
        while let Some(caller) = callers.join_next().await {
            match caller.unwrap() {
                Ok(_) => started += 1,
                Err(error) => assert!(matches!(error, CommandError::Conflict(_)), "{error:?}"),
            }
        }
        assert_eq!(started, 1);
    }
}

#[sqlx::test]
async fn one_caller_is_the_first_for_a_market(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut callers = JoinSet::new();
    for _ in 0..20 {
        let shop = Arc::clone(&shop);
        callers.spawn(async move {
            let methods = serde_json::json!({"methods": [{"provider": "bank", "name": "a"}]});
            shop.put("/markets/2", &methods).await.0
        });
    }
    let mut answers = Vec::new();
    while let Some(caller) = callers.join_next().await {
        answers.push(caller.unwrap());
    }
    answers.sort_unstable();
    assert_eq!((answers[0], answers[1], answers[19]), (200, 409, 409));
}

/// Nobody overwrites what somebody else has saved a moment before.
#[sqlx::test]
async fn one_of_many_edits_is_saved(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for version in 1..=10 {
        let mut callers = JoinSet::new();
        for caller in 0..20 {
            let shop = Arc::clone(&shop);
            callers.spawn(async move {
                let methods = serde_json::json!([{"provider": "bank", "name": format!("{version}/{caller}")}]);
                let edit = serde_json::json!({"version": version.to_string(), "methods": methods});
                shop.put("/markets/1", &edit).await.0
            });
        }
        let mut answers = callers.join_all().await;
        answers.sort_unstable();
        assert_eq!((answers[0], answers[1], answers[19]), (200, 409, 409));
    }
}
