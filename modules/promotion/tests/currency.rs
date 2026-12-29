//! Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::EditMarket;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::shop;

#[sqlx::test]
async fn a_currency_with_a_promotion_stays(db: PgPool) {
    let shop = shop(&db).await;
    let change = |version: &str, currency: &str| {
        shop.run::<EditMarket>(json!({"id": "1", "version": version, "currency": currency}))
    };
    change("1", "CHF").await.unwrap();
    change("2", "EUR").await.unwrap();
    shop.add("Sale", json!({"percent": "10"})).await;
    let refused = change("3", "CHF").await.unwrap_err();
    assert_eq!(refused.kind(), "invalid_input");
}
