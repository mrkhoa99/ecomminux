//! The prices that a visitor sees. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddChannel, EditProduct, SetOffers, SetProductState};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{FIVE_CENTS, Shop, euro, in_hours, mistake, mistakes, shop, shop_with, yen};

async fn open(shop: &Shop) {
    let sql = "UPDATE catalog.market SET open = true; UPDATE catalog.channel SET open = true";
    sqlx::raw_sql(sql).execute(&shop.db).await.unwrap();
}

/// Asks without a key.
async fn ask(shop: &Shop, channel: &str, fields: &str) -> (u16, Value) {
    let address = format!("/channels/{channel}/prices?{fields}");
    let answer = shop.send(None, "GET", &address, "", String::new()).await;
    (answer.0, serde_json::from_str(&answer.1).unwrap())
}

/// Such as `7.00 = 70.00 before 9.00`, or `none`.
async fn prices(shop: &Shop, channel: &str, variants: &[&String], quantity: u32) -> Vec<String> {
    let ids: Vec<_> = variants.iter().map(|id| id.as_str()).collect();
    let fields = format!("variants={}&quantity={quantity}", ids.join(","));
    let (status, answer) = ask(shop, channel, &fields).await;
    assert_eq!(status, 200, "{answer}");
    let prices = answer["prices"].as_array().unwrap();
    let own: Vec<_> = prices.iter().map(|one| one["variant"].as_str()).collect();
    let expected: Vec<_> = ids.into_iter().map(Some).collect();
    assert_eq!(own, expected);
    let text = |one: &Value| {
        let Some(price) = one["price"]["amount"].as_str() else {
            assert!(one["total"].is_null() && one["former"].is_null(), "{one}");
            return "none".to_owned();
        };
        let mut text = format!("{price} = {}", one["total"]["amount"].as_str().unwrap());
        if let Some(former) = one["former"]["amount"].as_str() {
            text += &format!(" before {former}");
        }
        text
    };
    prices.iter().map(text).collect()
}

#[sqlx::test]
async fn a_visitor_sees_the_prices_of_a_channel(db: PgPool) {
    let shop = shop_with(&db, vec![FIVE_CENTS]).await;
    open(&shop).await;
    let (_, ids) = shop.product(&["S", "M", "L"]).await;
    shop.base(&ids[0], euro("9.01")).await;
    shop.base(&ids[1], euro("12")).await;
    let price = json!([{"variant": ids[0], "price": yen("1500")}]);
    assert_eq!(shop.set("2", price).await.0, 200);
    shop.wait("10 days").await;
    let sale = shop.list(Some(&in_hours(-1)), None).await;
    shop.in_list(&sale, &ids[0], 1, euro("7")).await;
    shop.in_list(&sale, &ids[1], 10, euro("11")).await;
    let later = shop.list(Some(&in_hours(1)), None).await;
    shop.in_list(&later, &ids[0], 1, euro("5")).await;

    let all = [&ids[1], &ids[0], &ids[2]];
    let one = prices(&shop, "eu_web", &all, 1).await;
    assert_eq!(one, ["12.00 = 12.00", "7.00 = 7.00 before 9.00", "none"]);
    let ten = prices(&shop, "eu_web", &all, 10).await;
    assert_eq!(ten, ["11.00 = 110.00", "7.00 = 70.00 before 9.00", "none"]);
    let japan = prices(&shop, "jp_web", &all, 2).await;
    assert_eq!(japan, ["none", "1500 = 3000", "none"]);

    // The exact answer of the contract, and nothing more. FR-009.
    let (_, answer) = ask(&shop, "eu_web", &format!("variants={},{}", ids[0], ids[2])).await;
    let expected = json!({"prices": [
        {"variant": ids[0], "price": euro("7.00"), "total": euro("7.00"), "former": euro("9.00")},
        {"variant": ids[2], "price": null, "total": null, "former": null},
    ]});
    assert_eq!(answer, expected);
}

/// FR-009. They all look like a variant without a price.
#[sqlx::test]
async fn hidden_variants_have_no_price(db: PgPool) {
    let shop = shop(&db).await;
    let outlet = json!({"market": "1", "code": "outlet", "name": "Outlet"});
    shop.run::<AddChannel>(outlet).await.unwrap();
    open(&shop).await;
    let (shirt, ids) = shop.product(&["A", "B"]).await;
    let (draft, drafts) = shop.product(&["C"]).await;
    let (cap, caps) = shop.product(&["D"]).await;
    for id in [&ids[0], &ids[1], &drafts[0], &caps[0]] {
        shop.base(id, euro("9")).await;
    }
    let all = [&ids[0], &ids[1], &drafts[0], &caps[0], &"999".to_owned()];
    let there = "9.00 = 9.00";
    let before = prices(&shop, "eu_web", &all, 1).await;
    assert_eq!(before, [there, there, there, there, "none"]);

    let archive = json!({"id": shirt, "version": "2",
        "variants": [{"id": ids[1], "archived": true}]});
    shop.run::<EditProduct>(archive).await.unwrap();
    let state = json!({"id": draft, "version": "2", "state": "archived"});
    shop.run::<SetProductState>(state).await.unwrap();
    // Only the channel 1 does not offer it.
    let offers = json!({"channel": "eu_web", "products": [cap], "offered": "no"});
    shop.run::<SetOffers>(offers).await.unwrap();
    let after = prices(&shop, "eu_web", &all, 1).await;
    assert_eq!(after, [there, "none", "none", "none", "none"]);
    let outlet = prices(&shop, "outlet", &all, 1).await;
    assert_eq!(outlet, [there, "none", "none", there, "none"]);
    // The whole market does not offer it, and the outlet follows it.
    let offers = json!({"market": "1", "products": [cap], "offered": "no"});
    shop.run::<SetOffers>(offers).await.unwrap();
    let outlet = prices(&shop, "outlet", &all, 1).await;
    assert_eq!(outlet, [there, "none", "none", "none", "none"]);
    // The module with its delivery kind is not in the project any more.
    let gone = "UPDATE catalog.variant SET delivery = 'by_drone' WHERE sku = 'A'";
    sqlx::query(gone).execute(&shop.db).await.unwrap();
    assert_eq!(prices(&shop, "eu_web", &all, 1).await, ["none"; 5]);
}

#[sqlx::test]
async fn a_wrong_question_is_explained(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    // Nothing is open yet.
    let one = format!("variants={}", ids[0]);
    assert_eq!(ask(&shop, "eu_web", &one).await.0, 404);
    open(&shop).await;
    assert_eq!(ask(&shop, "eu_web", &one).await.0, 200);
    assert_eq!(ask(&shop, "99", &one).await.0, 404);
    let numbers = |end: u32| {
        let all: Vec<_> = (1..=end).map(|id| id.to_string()).collect();
        format!("variants={}", all.join(","))
    };
    assert_eq!(ask(&shop, "eu_web", &numbers(100)).await.0, 200);
    for (fields, field, code) in [
        (String::new(), "variants", "required"),
        ("variants=".to_owned(), "variants", "required"),
        ("variants=1,x".to_owned(), "variants", "invalid"),
        ("variants=1,,2".to_owned(), "variants", "invalid"),
        ("variants=-1".to_owned(), "variants", "invalid"),
        ("variants=1,2,1".to_owned(), "variants", "repeated"),
        (numbers(101), "variants", "too_many"),
        (format!("{one}&quantity=0"), "quantity", "invalid"),
    ] {
        let (status, answer) = ask(&shop, "eu_web", &fields).await;
        assert_eq!(status, 422, "{fields}: {answer}");
        assert_eq!(mistakes(&answer), [mistake(field, code)], "{fields}");
    }
    shop.base(&ids[0], euro("1000000000000")).await;
    let (status, answer) = ask(&shop, "eu_web", &format!("{one}&quantity=1000000")).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(mistakes(&answer), [mistake("quantity", "too_large")]);
}
