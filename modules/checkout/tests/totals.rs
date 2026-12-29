//! What a cart costs, from the spec `043-cart-totals`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use catalog::api::SetProductState;
use ecomminux_kernel::Module;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::service::Replacement;
use promotion::api::{EditCoupon, UseCoupons};
use serde_json::{Value, json};
use shipping::api::{Answering, Parcel, RATES, ShippingRates};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, euro, shop, shop_with};
use tax::api::SetProductTaxClass;

#[sqlx::test]
async fn prices_with_tax(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.promotion("Spring", "10", &[], None).await;
    let mug = shop.sold("MUG", "50", Value::Null).await;
    shop.put_in(ANNA, &mug, 2).await;
    shop.to_paris(ANNA).await;
    // 95.00 x 20 / 120
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 10.00 + 5.00 = 95.00, tax 15.83"
    );
    let product = shop
        .texts("SELECT id::text FROM catalog.product")
        .await
        .remove(0);
    let method = |code: &str, price: &str| json!({"code": code, "name": format!("By {code}"), "price": euro(price)});
    let expected = json!({
        "lines": [{"variant": mug, "product": product, "sku": "MUG", "quantity": 2, "problem": null, "available": null,
            "total": euro("100.00"), "discount": euro("10.00"), "tax": euro("15.00")}],
        "discounts": [{"name": "Spring", "code": null, "amount": euro("10.00")}],
        "codes": [],
        "address": {"country": "FR", "postcode": "75001"},
        "shipping_needed": true,
        "shipping_methods": [method("standard", "5.00"), method("express", "12.00")],
        "shipping_method": "standard",
        "goods": euro("100.00"), "discount": euro("10.00"), "shipping": euro("5.00"), "tax": euro("15.83"), "total": euro("95.00"),
        "prices_include_tax": true,
        "taxes": [{"percent": "20", "net": euro("79.17"), "tax": euro("15.83"), "gross": euro("95.00")}],
        "missing": [],
    });
    assert_eq!(shop.read(ANNA).await, expected);
    // The choices stay, and the price is the one of now.
    let version = shop
        .texts("SELECT version::text FROM pricing.base_price")
        .await
        .remove(0);
    shop.price(&mug, "60", json!(version)).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "120.00 - 12.00 + 5.00 = 113.00, tax 18.83"
    );
}

#[sqlx::test]
async fn prices_without_tax(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(false).await;
    shop.promotion("Spring", "10", &[], None).await;
    let (mug, book) = (
        shop.sold("MUG", "50", Value::Null).await,
        shop.sold("BOOK", "10", Value::Null).await,
    );
    let product = shop
        .texts(&format!(
            "SELECT product_id::text FROM catalog.variant WHERE id = {book}"
        ))
        .await;
    let books = json!({"class": "books", "products": product});
    shop.run::<SetProductTaxClass>(books).await.unwrap();
    shop.put_in(ANNA, &mug, 2).await;
    shop.put_in(ANNA, &book, 1).await;
    shop.to_paris(ANNA).await;
    // 95.00 with 20%, and 9.00 with 5.5% is 0.495.
    assert_eq!(
        shop.sum(ANNA).await,
        "110.00 - 11.00 + 5.00 = 123.50, tax 19.50"
    );
    let answer = shop.read(ANNA).await;
    assert_eq!(answer["prices_include_tax"], false);
    let taxes: Vec<_> = answer["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| &line["tax"])
        .collect();
    assert_eq!(taxes, [&euro("18.00"), &euro("0.50")]);
    shop.choose(ANNA, "shipping_method", json!({"method": "express"}))
        .await;
    assert_eq!(
        shop.sum(ANNA).await,
        "110.00 - 11.00 + 12.00 = 131.90, tax 20.90"
    );
}

#[sqlx::test]
async fn a_gift_card_is_not_shipped(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    let card = shop
        .sold("CARD", "60", json!({"delivery": "gift_card"}))
        .await;
    shop.put_in(ANNA, &card, 1).await;
    assert_eq!(shop.sum(ANNA).await, "60.00 - 0.00 + ? = ?, tax ?, address");
    assert_eq!(shop.read(ANNA).await["shipping_needed"], Value::Null);
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    assert_eq!(shop.sum(ANNA).await, "60.00 - 0.00 + ? = 60.00, tax 10.00");
    // A method from before does not cost anything.
    shop.choose(ANNA, "shipping_method", json!({"method": "standard"}))
        .await;
    let answer = shop.read(ANNA).await;
    assert_eq!(answer["total"], euro("60.00"));
    assert_eq!(
        (&answer["shipping_needed"], &answer["shipping_methods"]),
        (&json!(false), &json!([]))
    );
}

#[sqlx::test]
async fn shipping_counts_what_the_goods_cost_after_discounts(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.method("free", "7", json!({"free_from": euro("91")}))
        .await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "shipping_method", json!({"method": "free"}))
        .await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + 0.00 = 100.00, tax 16.67"
    );
    shop.promotion("Spring", "10", &[], None).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 10.00 + 7.00 = 97.00, tax 16.17"
    );
    shop.promotion("All", "100", &[], None).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 100.00 + 7.00 = 7.00, tax 1.17"
    );
}

#[sqlx::test]
async fn codes_count_or_say_why_not(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    shop.to_paris(ANNA).await;
    shop.promotion("Secret sale", "50", &["HIDDEN"], None).await;
    let early = shop
        .promotion("Early birds", "10", &["EARLY", "TWIN"], Some(1))
        .await;
    let stopped = shop.promotion("Old", "20", &["OLD"], None).await;
    let stop = json!({"id": stopped[0].to_string(), "version": "1", "stopped": true});
    shop.run::<EditCoupon>(stop).await.unwrap();

    let answer = shop.read(ANNA).await.to_string();
    for secret in ["Secret", "HIDDEN", "Early", "EARLY"] {
        assert!(!answer.contains(secret), "{answer}");
    }
    shop.choose(
        ANNA,
        "codes",
        json!({"codes": [" early", "nobody", "old", "twin"]}),
    )
    .await;
    let answer = shop.read(ANNA).await;
    let code = |code: &str, reason: Value| json!({"code": code, "reason": reason});
    let expected = json!([
        code("EARLY", Value::Null),
        code("NOBODY", json!("unknown")),
        code("OLD", json!("stopped")),
        code("TWIN", json!("same_promotion"))
    ]);
    assert_eq!(answer["codes"], expected);
    let expected = json!([{"name": "Early birds", "code": "EARLY", "amount": euro("10.00")}]);
    assert_eq!(answer["discounts"], expected);
    // A code that does not count is no reason against an order.
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 10.00 + 5.00 = 95.00, tax 15.83"
    );
    assert!(!answer.to_string().contains("Secret"));
    // Reading does not use a code, but an order does.
    let used = json!({"order": "1", "coupons": [early[0].to_string()]});
    shop.run::<UseCoupons>(used).await.unwrap();
    let answer = shop.read(ANNA).await;
    assert_eq!(answer["codes"][0], code("EARLY", json!("used_up")));
    assert_eq!(answer["codes"][3], code("TWIN", Value::Null));
    assert_eq!(answer["discounts"][0]["code"], "TWIN");
    shop.choose(ANNA, "codes", json!({"codes": []})).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + 5.00 = 105.00, tax 17.50"
    );
}

#[sqlx::test]
async fn the_answer_says_what_is_missing(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "0.00 - 0.00 + ? = ?, tax ?, no_lines, address"
    );
    shop.put_in(ANNA, &mug, 1).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + ? = ?, tax ?, address"
    );
    let answer = shop.read(ANNA).await;
    assert_eq!(
        (&answer["address"], &answer["shipping_method"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&answer["taxes"], &answer["shipping_methods"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(
        (&answer["prices_include_tax"], &answer["lines"][0]["tax"]),
        (&Value::Null, &Value::Null)
    );

    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + ? = ?, tax ?, shipping_method"
    );
    assert_eq!(
        shop.read(ANNA).await["shipping_methods"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // A method that does not exist, and one that is only for Belgium.
    shop.method("belgium", "3", json!({"countries": ["BE"]}))
        .await;
    for method in ["plane", "belgium"] {
        shop.choose(ANNA, "shipping_method", json!({"method": method}))
            .await;
        assert_eq!(
            shop.sum(ANNA).await,
            "100.00 - 0.00 + ? = ?, tax ?, shipping_method"
        );
        assert_eq!(shop.read(ANNA).await["shipping_method"], method);
    }
    // Belgium has no tax rates. That is never a sum without tax.
    shop.choose(ANNA, "address", json!({"country": "BE"})).await;
    assert_eq!(shop.sum(ANNA).await, "100.00 - 0.00 + 3.00 = ?, tax ?, tax");
    let answer = shop.read(ANNA).await;
    assert_eq!(
        (&answer["prices_include_tax"], &answer["lines"][0]["tax"]),
        (&Value::Null, &Value::Null)
    );
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    shop.choose(ANNA, "shipping_method", json!({"method": "express"}))
        .await;
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + 12.00 = 112.00, tax 18.67"
    );
    // Nobody has said whether the prices include tax.
    sqlx::raw_sql("DELETE FROM tax.market")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + 12.00 = ?, tax ?, tax"
    );
    // The country has left the market.
    sqlx::raw_sql("UPDATE catalog.market SET countries = '{BE}' WHERE id = 1")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + ? = ?, tax ?, address"
    );
    assert_eq!(shop.read(ANNA).await["address"]["country"], "FR");
}

#[sqlx::test]
async fn no_method_fits(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    let missing = async || shop.read(ANNA).await["missing"].clone();
    assert_eq!(missing().await, json!(["no_shipping"]));
    // Staff would see `weight_missing` here.
    shop.method(
        "heavy",
        "5",
        json!({"rates": [{"up_to": 1000, "price": euro("5")}]}),
    )
    .await;
    assert_eq!(missing().await, json!(["no_shipping"]));
    let answer = shop.read(ANNA).await.to_string();
    assert!(
        !answer.contains("heavy") && !answer.contains("weight"),
        "{answer}"
    );
    shop.method("paris", "5", json!({"only_postcodes": ["75"]}))
        .await;
    assert_eq!(missing().await, json!(["postcode"]));
    shop.choose(
        ANNA,
        "address",
        json!({"country": "FR", "postcode": "20-000"}),
    )
    .await;
    assert_eq!(missing().await, json!(["no_shipping"]));
    shop.choose(
        ANNA,
        "address",
        json!({"country": "FR", "postcode": "75 001"}),
    )
    .await;
    assert_eq!(missing().await, json!(["shipping_method"]));
    assert_eq!(shop.read(ANNA).await["address"]["postcode"], "75 001");
}

#[sqlx::test]
async fn lines_that_cannot_be_bought(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    let mug = shop.sold("MUG", "0.01", Value::Null).await;
    let free = shop.sold("CUP", "", Value::Null).await;
    let gone = shop.sold("GONE", "50", Value::Null).await;
    for (variant, quantity) in [(&gone, 1), (&free, 1), (&mug, 1500)] {
        shop.put_in(ANNA, variant, quantity).await;
    }
    shop.to_paris(ANNA).await;
    let product = shop
        .texts(&format!(
            "SELECT product_id::text FROM catalog.variant WHERE id = {gone}"
        ))
        .await;
    let version = shop
        .texts(&format!(
            "SELECT version::text FROM catalog.product WHERE id = {}",
            product[0]
        ))
        .await;
    let archive = json!({"id": product[0], "version": version[0], "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    assert_eq!(
        shop.sum(ANNA).await,
        "15.00 - 0.00 + 5.00 = 20.00, tax 3.33, lines"
    );
    let answer = shop.read(ANNA).await;
    let line = |place: usize| {
        let line = &answer["lines"][place];
        (
            line["problem"].clone(),
            line["sku"].clone(),
            line["available"].clone(),
            line["total"].clone(),
            line["tax"].clone(),
        )
    };
    assert_eq!(
        line(0),
        (
            json!("not_for_sale"),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null
        )
    );
    assert_eq!(
        line(1),
        (
            json!("no_price"),
            json!("CUP"),
            Value::Null,
            Value::Null,
            Value::Null
        )
    );
    assert_eq!(
        line(2),
        (
            json!("not_enough"),
            json!("MUG"),
            json!(1000),
            euro("15.00"),
            euro("2.50")
        )
    );
    assert_eq!(answer["lines"][1]["discount"], Value::Null);
    // Only lines without a price: there is nothing to pay.
    shop.put_in(BEN, &free, 1).await;
    shop.to_paris(BEN).await;
    assert_eq!(shop.sum(BEN).await, "0.00 - 0.00 + ? = ?, tax ?, lines");
}

struct Asleep;

impl ShippingRates for Asleep {
    fn rates<'a>(&'a self, _: &'a Database, _: &'a Parcel) -> Answering<'a> {
        Box::pin(std::future::pending())
    }
}

struct SlowCompany;

impl Module for SlowCompany {
    fn name(&self) -> &'static str {
        "slow_company"
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![RATES.replace(Arc::new(Asleep))]
    }
}

#[sqlx::test]
async fn a_company_does_not_answer(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(SlowCompany)]).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.put_in(ANNA, &mug, 1).await;
    // Nobody asks the company without an address.
    assert_eq!(
        shop.sum(ANNA).await,
        "100.00 - 0.00 + ? = ?, tax ?, address"
    );
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    let begin = Instant::now();
    let (status, answer) = shop
        .send(ANNA, "GET", "checkout/channels/eu_web", Value::Null)
        .await;
    assert_eq!(status, 503, "{answer}");
    assert!(begin.elapsed() < Duration::from_secs(7));
    let (status, _) = shop
        .send(ANNA, "GET", "cart/channels/eu_web", Value::Null)
        .await;
    assert_eq!(status, 200);
}

/// An order names what is missing with the same words.
#[test]
fn codes_of_what_is_missing() {
    use checkout::api::Missing::{
        Address, Lines, NoLines, NoShipping, Postcode, ShippingMethod, Tax,
    };
    for missing in [
        NoLines,
        Lines,
        Address,
        Postcode,
        NoShipping,
        ShippingMethod,
        Tax,
    ] {
        assert_eq!(json!(missing), missing.code());
    }
}
