//! Who has ordered: a guest or a customer (spec 087). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, ORDERS, Shop, body, placed, read_own, shop, viewer};
use tower::ServiceExt;

/// The guest registers. Gives the header of the customer.
async fn register(shop: &Shop, guest: &str) -> String {
    let new = json!({"name": "Eva", "email": "eva@example.com", "password": "correct horse"});
    let request = Request::post("/v1/customer/accounts").header("Visitor", guest);
    let request = request.header("Content-Type", "application/json");
    let request = request.body(Body::from(new.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let answer = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&answer.unwrap()).unwrap();
    format!("Bearer {}", answer["session"].as_str().unwrap())
}

#[sqlx::test]
async fn staff_see_who_has_ordered(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.sold("MUG", "30", Value::Null).await;
    // Orders 1 and 2 are of guests. Then Anna registers, and orders 3 as a customer.
    let mut numbers = Vec::new();
    for guest in [ANNA, BEN] {
        shop.put_in(guest, &mug, 1).await;
        shop.to_paris(guest).await;
        numbers.push(placed(&shop, guest, "35.00").await);
    }
    let eva = register(&shop, ANNA).await;
    let line = json!({"variant": mug, "quantity": 1});
    for (method, address, body) in [
        ("POST", "cart/channels/eu_web/lines", line),
        (
            "PUT",
            "checkout/channels/eu_web/address",
            json!({"country": "FR"}),
        ),
        (
            "PUT",
            "checkout/channels/eu_web/shipping_method",
            json!({"method": "standard"}),
        ),
        ("POST", ORDERS, body("35.00")),
    ] {
        let who = Some(("Authorization", &*eva));
        let (status, answer) = shop.request(who, method, address, None, &body).await;
        assert_eq!(status, 200, "{address}: {answer}");
    }

    let key = viewer(&shop).await;
    let staff = async |address: &str| {
        let who = Some(("Authorization", &*key));
        shop.request(who, "GET", address, None, &Value::Null).await
    };
    let list = async |filter: &str| {
        let (status, list) = staff(&format!("admin/sales/orders?{filter}")).await;
        assert_eq!(status, 200, "{list}");
        let items = list["items"].as_array().unwrap().iter();
        let items = items.map(|one| json!([one["id"], one["guest"], one["customer"]]));
        (Value::from_iter(items), list["next"].clone())
    };
    // Numbers and not `true` or `false`. The first order stays one of a guest.
    let (one, two) = (json!(["1", 1, null]), json!(["2", 1, null]));
    let three = json!(["3", 0, "1"]);
    assert_eq!(list("").await.0, json!([three, two, one]));
    assert_eq!(list("guest=0").await.0, json!([three]));
    assert_eq!(list("guest=1").await.0, json!([two, one]));
    // Only what the account has ordered, and not what somebody else ordered with any address.
    assert_eq!(list("customer=1").await.0, json!([three]));
    assert_eq!(list("customer=1&guest=1").await.0, json!([]));
    assert_eq!(list("customer=2").await.0, json!([]));
    // Pages keep the filter.
    let (page, next) = list("guest=1&limit=1").await;
    assert_eq!(page, json!([two]));
    let next = format!("guest=1&limit=1&after={}", next.as_str().unwrap());
    assert_eq!(list(&next).await, (json!([one]), Value::Null));

    let (_, order) = staff("admin/sales/orders/3").await;
    assert_eq!(
        (&order["guest"], &order["customer"]),
        (&json!(0), &json!("1"))
    );
    let (_, order) = read_own(&shop, BEN, &numbers[1]).await;
    assert_eq!(
        (&order["guest"], &order["customer"]),
        (&json!(1), &Value::Null)
    );

    for wrong in ["2", "-1", "true", "yes"] {
        let (status, answer) = staff(&format!("admin/sales/orders?guest={wrong}")).await;
        assert_eq!(status, 422, "{wrong}: {answer}");
        assert!(answer.to_string().contains("guest"), "{answer}");
    }
}
