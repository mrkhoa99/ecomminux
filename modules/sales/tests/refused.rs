//! Nothing is saved if anything is wrong. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::Module;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::service::Replacement;
use serde_json::{Value, json};
use shipping::api::{Answering, Parcel, RATES, ShippingRates};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, euro, mistakes, place, place_while, placed, saved, shop, shop_with, with,
};

const NOTHING: [i64; 6] = [0; 6];

/// One shirt for EUR 30.00 with the code `WINTER`, for EUR 32.00 with shipping.
async fn ready(shop: &Shop, guest: &str) -> String {
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.promotion("Winter", "10", &["WINTER"], Some(1)).await;
    shop.put_in(guest, &shirt, 1).await;
    shop.to_paris(guest).await;
    shop.choose(guest, "codes", json!({"codes": ["WINTER"]}))
        .await;
    shirt
}

async fn refused(shop: &Shop, body: Value, expected: &[&str]) {
    let (status, answer) = place(shop, ANNA, body).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(mistakes(&answer), expected, "{answer}");
}

#[sqlx::test]
async fn something_is_missing(db: PgPool) {
    let shop = shop(&db).await;
    let ask = async |expected: &[&str]| refused(&shop, body("35.00"), expected).await;
    ask(&["cart no_lines", "cart address"]).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.put_in(ANNA, &shirt, 1).await;
    ask(&["cart address"]).await;
    // Belgium has no tax rates.
    shop.choose(ANNA, "address", json!({"country": "BE"})).await;
    ask(&["cart shipping_method"]).await;
    shop.choose(ANNA, "shipping_method", json!({"method": "standard"}))
        .await;
    ask(&["cart tax"]).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    shop.put_in(ANNA, &shirt, 1000).await;
    ask(&["cart lines"]).await;
    assert_eq!(saved(&shop).await, NOTHING);
    assert_eq!(shop.read(ANNA).await["lines"][0]["quantity"], 1001);
    // No permission is needed, but a channel and a visitor.
    let (status, _) = shop
        .send(ANNA, "POST", "sales/channels/9/orders", body("1.00"))
        .await;
    assert_eq!(status, 404);
    let (status, _) = shop
        .request(None, "POST", support::ORDERS, None, &body("1.00"))
        .await;
    assert_eq!(status, 400);
}

#[sqlx::test]
async fn wrong_input(db: PgPool) {
    let shop = shop(&db).await;
    ready(&shop, ANNA).await;
    let long = "é".repeat(201);
    for (changes, expected) in [
        (
            json!({"email": " ", "name": " ", "street": "", "city": ""}),
            &[
                "name required",
                "street required",
                "city required",
                "email invalid",
            ][..],
        ),
        (json!({"email": "ada"}), &["email invalid"]),
        (json!({"email": "@example.com"}), &["email invalid"]),
        (json!({"email": "ada@"}), &["email invalid"]),
        (json!({"email": "a da@example.com"}), &["email invalid"]),
        // An account refuses these too, because no email can reach them.
        (json!({"email": "ada@example"}), &["email invalid"]),
        (json!({"email": "ada@example..com"}), &["email invalid"]),
        (json!({"email": "ada,bob@example.com"}), &["email invalid"]),
        (
            json!({"email": format!("{}@example.com", "a".repeat(243))}),
            &["email invalid"],
        ),
        (
            json!({"name": long, "street": long, "city": long}),
            &["name invalid", "street invalid", "city invalid"],
        ),
        (
            json!({"company": long, "region": long}),
            &["company invalid", "region invalid"],
        ),
        (
            json!({"name": "a\nb", "phone": "1".repeat(51)}),
            &["name invalid", "phone invalid"],
        ),
        (json!({"payment": null}), &["payment required"]),
        (
            json!({"payment": {"provider": "bank", "token": "a"}}),
            &["payment.provider not_offered"],
        ),
        (
            json!({"payment": {"provider": "test", "token": "4242 4242 4242 4242"}}),
            &["payment.token card_number"],
        ),
        (json!({"total": euro("31.99")}), &["total changed"]),
        (
            json!({"total": {"amount": "3200", "currency": "JPY"}}),
            &["total changed"],
        ),
    ] {
        refused(&shop, with(body("32.00"), changes), expected).await;
    }
    assert_eq!(saved(&shop).await, NOTHING);
    // The longest that are allowed.
    let most = "é".repeat(200);
    let email = format!("{}@example.com", "a".repeat(242));
    let most = json!({"email": email, "name": most, "company": most, "street": most, "city": most, "region": most,
        "phone": "1".repeat(50)});
    let (status, answer) = place(&shop, ANNA, with(body("32.00"), most)).await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test]
async fn another_price_than_shown(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop, ANNA).await;
    shop.price(&shirt, "40", json!("1")).await;
    let (status, answer) = place(&shop, ANNA, body("32.00")).await;
    assert_eq!(status, 422);
    assert_eq!(mistakes(&answer), ["total changed"]);
    let message = answer["problems"][0]["message"].as_str().unwrap();
    assert!(message.contains("41.00"), "{message}");
    // Less is another price too.
    shop.price(&shirt, "20", json!("2")).await;
    refused(&shop, body("41.00"), &["total changed"]).await;
    assert_eq!(saved(&shop).await, NOTHING);
    placed(&shop, ANNA, "23.00").await;
}

/// Everything that can change between the check of the total and saving. Then nothing at all is saved.
#[sqlx::test]
async fn something_changes_in_the_last_moment(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = ready(&shop, ANNA).await;
    let scarf = shop.sold("SCARF", "5", json!({})).await;
    let add =
        format!("INSERT INTO cart.line (cart_id, variant_id, quantity) VALUES (1, {scarf}, 1)");
    for (change, back, expected) in [
        (
            "UPDATE cart.line SET quantity = 2",
            "UPDATE cart.line SET quantity = 1",
            None,
        ),
        (
            &*add,
            &*format!("DELETE FROM cart.line WHERE variant_id = {scarf}"),
            None,
        ),
        (
            "DELETE FROM cart.line",
            &*format!(
                "INSERT INTO cart.line (cart_id, variant_id, quantity) VALUES (1, {shirt}, 1)"
            ),
            None,
        ),
        (
            "UPDATE inventory.level SET quantity = 0",
            "UPDATE inventory.level SET quantity = 10",
            Some("lines[0].quantity not_enough"),
        ),
        (
            "UPDATE promotion.coupon SET used = 1",
            "UPDATE promotion.coupon SET used = 0",
            Some("codes used_up"),
        ),
        (
            "UPDATE payment.market SET providers = '{}', names = '{}', instructions = '{}', days = '{}'",
            "UPDATE payment.market SET providers = '{test}', names = '{Card}', instructions = '{null}', days = '{null}'",
            Some("payment.provider not_offered"),
        ),
    ] {
        let (status, answer) = place_while(&shop, ANNA, body("32.00"), change).await;
        match expected {
            None => assert_eq!(status, 409, "{change}: {answer}"),
            Some(expected) => assert_eq!(mistakes(&answer), [expected], "{change}: {answer}"),
        }
        assert_eq!(saved(&shop).await, NOTHING, "{change}");
        sqlx::raw_sql(sqlx::AssertSqlSafe(back.to_owned()))
            .execute(&shop.db)
            .await
            .unwrap();
        assert_eq!(shop.read(ANNA).await["total"], euro("32.00"), "{change}");
    }
    // Without a change, the same way ends well.
    let (status, answer) = place_while(&shop, ANNA, body("32.00"), "SELECT 1").await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(saved(&shop).await, [1, 1, 1, 1, 1, 1]);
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

/// Meanwhile, no transaction is open, so nobody else has to wait.
#[sqlx::test]
async fn a_company_does_not_answer(db: PgPool) {
    let shop = Arc::new(shop_with(&db, vec![Box::new(SlowCompany)], true).await);
    ready(&shop, ANNA).await;
    let own = Arc::clone(&shop);
    let order = tokio::spawn(async move { place(&own, ANNA, body("32.00")).await });
    let open = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND pid <> pg_backend_pid()
             AND backend_type = 'client backend' AND xact_start IS NOT NULL";
    let (mut quiet, mut busy) = (0, 0);
    while !order.is_finished() {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match shop.number(open).await {
            0 => quiet += 1,
            _ => busy += 1,
        }
    }
    // A short look at the database is fine.
    assert!(quiet > 10 && quiet > 3 * busy, "{quiet} {busy}");
    let (status, answer) = order.await.unwrap();
    assert_eq!(status, 503, "{answer}");
    assert_eq!(saved(&shop).await, NOTHING);
}

#[sqlx::test]
async fn two_guests_do_not_share_anything(db: PgPool) {
    let shop = shop(&db).await;
    ready(&shop, ANNA).await;
    refused_for(&shop, BEN).await;
    placed(&shop, ANNA, "32.00").await;
    refused_for(&shop, BEN).await;
}

async fn refused_for(shop: &Shop, guest: &str) {
    let (_, answer) = place(shop, guest, body("32.00")).await;
    assert_eq!(mistakes(&answer), ["cart no_lines", "cart address"]);
}
