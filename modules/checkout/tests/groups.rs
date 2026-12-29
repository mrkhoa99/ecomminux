//! A customer pays the price of the group. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use customer::api::SetGroup;
use pricing::api::{AddPriceList, SetListPrices};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, Shop, euro, shop};
use tower::ServiceExt;

async fn customer(shop: &Shop) -> String {
    let new = json!({"name": "Eva", "email": "eva@example.com", "password": "correct horse"});
    let request = Request::post("/v1/customer/accounts").header("Content-Type", "application/json");
    let request = request.header("Visitor", "e".repeat(64));
    let request = request.body(Body::from(new.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&body.unwrap()).unwrap();
    answer["session"].as_str().unwrap().to_owned()
}

#[sqlx::test]
async fn a_customer_pays_the_price_of_the_group(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.promotion("Ten percent", "10", &[], None).await;
    let mug = shop.sold("MUG", "9.00", Value::Null).await;
    let list = json!({"market": "1", "group": "2", "name": "Wholesale",
        "starts_at": "2020-01-01T00:00:00Z"});
    shop.run::<AddPriceList>(list).await.unwrap();
    let price = json!({"id": "1", "prices": [{"variant": mug, "price": euro("7.00")}]});
    shop.run::<SetListPrices>(price).await.unwrap();

    let bearer = format!("Bearer {}", customer(&shop).await);
    let (eva, anna) = (("Authorization", &*bearer), ("Visitor", ANNA));
    let address = json!({"country": "FR", "postcode": "75001"});
    for who in [eva, anna] {
        for (method, path, body) in [
            (
                "POST",
                "cart/channels/eu_web/lines",
                json!({"variant": mug, "quantity": 10}),
            ),
            ("PUT", "checkout/channels/eu_web/address", address.clone()),
            (
                "PUT",
                "checkout/channels/eu_web/shipping_method",
                json!({"method": "standard"}),
            ),
        ] {
            let answer = shop.request(Some(who), method, path, None, &body).await;
            assert_eq!(answer.0, 200, "{answer:?}");
        }
    }
    // The price in the cart, and then the goods, the discount and the total.
    let sums = async |who| {
        let get = async |path| {
            shop.request(Some(who), "GET", path, None, &Value::Null)
                .await
                .1
        };
        let cart = get("cart/channels/eu_web").await;
        let totals = get("checkout/channels/eu_web").await;
        let of = |amount: &Value| amount["amount"].as_str().unwrap().to_owned();
        let all = [
            &cart["lines"][0]["price"],
            &totals["goods"],
            &totals["discount"],
            &totals["total"],
        ];
        all.map(of).join(" ")
    };
    let normal = "9.00 90.00 9.00 86.00";
    assert_eq!(
        (sums(eva).await, sums(anna).await),
        (normal.to_owned(), normal.to_owned())
    );
    shop.run::<SetGroup>(json!({"group": "2", "customers": ["1"]}))
        .await
        .unwrap();
    assert_eq!(sums(eva).await, "7.00 70.00 7.00 68.00");
    assert_eq!(sums(anna).await, normal);
}
