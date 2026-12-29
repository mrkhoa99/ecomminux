//! What a guest who signs in has chosen. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, Shop, shop, short};
use tower::ServiceExt;

/// Registers with `accounts`, or signs in with `sessions`.
async fn enter(shop: &Shop, guest: &str, what: &str) -> String {
    let mut body = json!({"email": "eva@example.com", "password": "correct horse"});
    if what == "accounts" {
        body["name"] = json!("Eva");
    }
    let request = Request::post(format!("/v1/customer/{what}")).header("Visitor", guest);
    let request = request.header("Content-Type", "application/json");
    let request = request.body(Body::from(body.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&body.unwrap()).unwrap();
    let session = answer["session"].as_str();
    format!("Bearer {}", session.unwrap_or_else(|| panic!("{answer}")))
}

#[sqlx::test]
async fn the_choices_come_along(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.promotion("Ten", "10", &["TEN"], None).await;
    shop.promotion("Half", "50", &["HALF"], None).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "codes", json!({"codes": ["ten"]})).await;
    let before = shop.sum(ANNA).await;
    assert!(
        before.starts_with("100.00 - 10.00 + 5.00 = 95.00"),
        "{before}"
    );
    let eva = enter(&shop, ANNA, "accounts").await;
    let read = async || {
        let who = Some(("Authorization", &*eva));
        let address = "checkout/channels/eu_web";
        shop.request(who, "GET", address, None, &Value::Null)
            .await
            .1
    };
    assert_eq!(short(&read().await), before);
    let count = "SELECT count(*) FROM checkout.choice";
    assert_eq!(shop.number(count).await, 1);

    // On another device, only another code. The address and the method stay.
    shop.choose(BEN, "codes", json!({"codes": ["half"]})).await;
    enter(&shop, BEN, "sessions").await;
    let after = short(&read().await);
    assert!(
        after.starts_with("100.00 - 50.00 + 5.00 = 55.00"),
        "{after}"
    );
    // And only another address.
    let address = json!({"country": "FR", "postcode": "69001"});
    shop.choose(ANNA, "address", address).await;
    enter(&shop, ANNA, "sessions").await;
    let now = read().await;
    assert_eq!(now["address"]["postcode"], "69001");
    assert_eq!(short(&now), after);
    assert_eq!(shop.number(count).await, 1);
    let log = shop.log().await;
    assert_eq!(log.iter().filter(|one| one.ends_with("deleted")).count(), 3);
}
