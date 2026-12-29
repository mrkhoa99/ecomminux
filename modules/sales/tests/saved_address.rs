//! A customer orders with a saved address (spec 062). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, ORDERS, body, shop, with};
use tower::ServiceExt;

/// With every field as long as it may be.
#[sqlx::test]
async fn a_saved_address_fits_the_checkout_and_the_order(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.sold("MUG", "30", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    let new = json!({"name": "Eva", "email": "eva@example.com", "password": "correct horse"});
    let request = Request::post("/v1/customer/accounts").header("Visitor", ANNA);
    let request = request.header("Content-Type", "application/json");
    let request = request.body(Body::from(new.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let answer = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&answer.unwrap()).unwrap();
    let eva = format!("Bearer {}", answer["session"].as_str().unwrap());
    let send = async |method, address, body: Value| {
        let who = Some(("Authorization", &*eva));
        let (status, answer) = shop.request(who, method, address, None, &body).await;
        assert_eq!(status, 200, "{answer}");
        answer
    };

    let long = "é".repeat(200);
    let address = json!({"name": long, "company": long, "street": long, "city": long,
        "region": long, "postcode": "ABC-123 DEF 456", "country": "FR", "phone": "1".repeat(50)});
    send("POST", "customer/addresses", json!({"address": address})).await;
    let saved = send("GET", "customer/addresses", Value::Null).await;
    let saved = &saved["addresses"][0]["address"];
    assert_eq!(*saved, address);

    let place = json!({"country": saved["country"], "postcode": saved["postcode"]});
    send("PUT", "checkout/channels/eu_web/address", place).await;
    let method = json!({"method": "standard"});
    send("PUT", "checkout/channels/eu_web/shipping_method", method).await;
    let mut fields = saved.clone();
    for field in ["country", "postcode"] {
        fields.as_object_mut().unwrap().remove(field);
    }
    let order = send("POST", ORDERS, with(body("35.00"), fields)).await;
    let number = order["number"].as_str().unwrap();
    // The order keeps its own copy.
    send("DELETE", "customer/addresses/1", json!({})).await;
    let order = send("GET", &format!("sales/my-orders/{number}"), Value::Null).await;
    assert_eq!(order["address"], address);
}
