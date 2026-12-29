//! Prices in lists for shoppers. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, SystemTime};

use catalog::api::{AddChannel, AddMarket, EditProduct};
use ecomminux_kernel::Module;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::money::UnitPrice;
use pricing::api::UNIT_PRICE;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, active, category, open_shop, open_shop_with, product, ready, work};

const NOTHING: [&str; 0] = [];

/// Such as `Mug 9.00 EUR+`. The plus says that another variant costs more.
fn short(item: &Value) -> String {
    let name = item["name"].as_str().unwrap();
    let varies = item["price_varies"].as_bool().unwrap();
    let price = &item["price"];
    if price.is_null() {
        assert!(!varies);
        return format!("{name} none");
    }
    let text = |field: &str| price[field].as_str().unwrap();
    let sign = if varies { "+" } else { "" };
    format!("{name} {} {}{sign}", text("amount"), text("currency"))
}

async fn list(shop: &Shop, fields: &str) -> Vec<String> {
    let (status, answer) = shop.get(None, &format!("/search/products?{fields}")).await;
    assert_eq!(status, 200, "{fields}: {answer}");
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(short)
        .collect()
}

/// Such as `3 from 1.00 to 9.00`.
async fn range(shop: &Shop, fields: &str) -> String {
    let (status, answer) = shop.get(None, &format!("/search/filters?{fields}")).await;
    assert_eq!(status, 200, "{fields}: {answer}");
    let price = &answer["price"];
    if price.is_null() {
        return "none".to_owned();
    }
    let end = |field: &str| {
        assert_eq!(price[field]["currency"], "EUR");
        price[field]["amount"].as_str().unwrap()
    };
    format!(
        "{} from {} to {}",
        price["products"],
        end("from"),
        end("to")
    )
}

/// A product with a variant for each size. The SKUs are such as `MUG-L`.
async fn sizes(shop: &Shop, name: &str, prices: &[(&str, Option<&str>)]) -> i64 {
    let sku = |size: &str| format!("{}-{size}", name.to_uppercase());
    let variants = prices
        .iter()
        .map(|(size, _)| json!({"sku": sku(size), "values": {"Size": size}}));
    let sizes: Vec<_> = prices.iter().map(|(size, _)| size).collect();
    let json = json!({"name": name, "options": [{"name": "Size", "values": sizes}],
        "variants": variants.collect::<Vec<_>>()});
    let id = active(shop, json).await;
    for (size, price) in prices {
        if price.is_some() {
            shop.price(1, &sku(size), *price).await;
        }
    }
    id
}

fn hours(hours: u64) -> Option<SystemTime> {
    Some(SystemTime::now() + Duration::from_secs(hours * 3600))
}

// Story 1

#[sqlx::test]
async fn a_product_has_its_lowest_price_in_the_market(db: PgPool) {
    let shop = open_shop(&db).await;
    let japan = json!({"code": "jp", "name": "JP", "currency": "JPY", "countries": ["JP"],
        "open": true});
    shop.run::<AddMarket>(japan).await.unwrap();
    let channel = json!({"market": "2", "code": "jp_web", "name": "Web", "open": true});
    shop.run::<AddChannel>(channel).await.unwrap();
    let shirt = sizes(&shop, "Shirt", &[("S", Some("19.9")), ("L", Some("24.90"))]).await;
    sizes(&shop, "Cap", &[("S", Some("5")), ("L", Some("5.00"))]).await;
    // A variant without a price does not cost more.
    sizes(&shop, "Sock", &[("S", None), ("L", Some("0.0125"))]).await;
    product(&shop, "Gift", json!({})).await;
    shop.price(1, "GIFT", Some("0")).await;
    product(&shop, "New", json!({})).await;
    shop.price(2, "SHIRT-L", Some("3200")).await;
    let mut indexer = ready(&shop).await;
    let europe = list(&shop, "channel=web").await;
    let expected = [
        "New none",
        "Gift 0.00 EUR",
        "Sock 0.0125 EUR",
        "Cap 5.00 EUR",
        "Shirt 19.90 EUR+",
    ];
    assert_eq!(europe, expected);
    let japan = list(&shop, "channel=jp_web").await;
    assert_eq!(japan[4], "Shirt 3200 JPY");
    assert_eq!(japan[3], "Cap none");

    // Only for one piece.
    let many = shop.price_list(1, (hours(0), None)).await;
    shop.in_list(many, "SHIRT-S", 10, Some("9")).await;
    let sku = "SELECT id::text FROM catalog.variant WHERE sku = 'CAP-S'";
    let archive = json!({"id": "2", "version": "2",
        "variants": [{"id": shop.texts(sku).await[0], "archived": true}]});
    shop.run::<EditProduct>(archive).await.unwrap();
    shop.price(1, "CAP-L", Some("6")).await;
    work(&mut indexer).await;
    let words = async |word: &str| list(&shop, &format!("channel=web&words={word}")).await;
    assert_eq!(words("shirt").await, ["Shirt 19.90 EUR+"]);
    assert_eq!(words("cap").await, ["Cap 6.00 EUR"]);

    shop.in_list(many, "SHIRT-L", 1, Some("9")).await;
    shop.price(1, "CAP-L", None).await;
    work(&mut indexer).await;
    assert_eq!(words("shirt").await, ["Shirt 9.00 EUR+"]);
    assert_eq!(words("cap").await, ["Cap none"]);
    assert_eq!(shirt, 1);
}

#[sqlx::test]
async fn lists_are_sorted_by_price(db: PgPool) {
    let shop = open_shop(&db).await;
    let mut ids = Vec::new();
    for (name, price) in [
        ("A", Some("5")),
        ("B", None),
        ("C", Some("20")),
        ("D", Some("5")),
        ("E", Some("0")),
        ("F", None),
        ("G", Some("100.5")),
    ] {
        ids.push(product(&shop, name, json!({})).await);
        shop.price(1, name, price).await;
    }
    category(&shop, "All", None, &ids).await;
    ready(&shop).await;
    for (sort, expected) in [("lowest_price", "EADCGBF"), ("highest_price", "GCADEBF")] {
        for more in ["", "&category=1"] {
            for limit in [1, 2, 3, 100] {
                let mut found = String::new();
                let mut after = String::new();
                loop {
                    let address = format!(
                        "/search/products?channel=web&sort={sort}{more}&limit={limit}{after}"
                    );
                    let (status, answer) = shop.get(None, &address).await;
                    assert_eq!(status, 200, "{address}: {answer}");
                    let items = answer["items"].as_array().unwrap().iter();
                    found.extend(items.map(|item| item["name"].as_str().unwrap()));
                    match answer["next"].as_str() {
                        Some(next) => after = format!("&after={next}"),
                        None => break,
                    }
                }
                assert_eq!(found, expected, "{sort}{more}, {limit}");
            }
        }
    }
}

// Story 2

#[sqlx::test]
async fn one_variant_has_the_price_and_the_size(db: PgPool) {
    let shop = open_shop(&db).await;
    sizes(&shop, "Mug", &[("S", Some("12")), ("L", Some("18"))]).await;
    sizes(&shop, "Cup", &[("S", Some("30")), ("L", Some("15"))]).await;
    sizes(&shop, "Jug", &[("L", None)]).await;
    ready(&shop).await;
    let found = async |more: &str| list(&shop, &format!("channel=web&{more}")).await;
    let (mug, cup) = ("Mug 12.00 EUR+", "Cup 15.00 EUR+");
    for (price, expected) in [
        ("12..15", vec![cup, mug]),
        ("12.000001..14.999999", vec![]),
        ("..12", vec![mug]),
        ("18..", vec![cup, mug]),
        ("18.01..", vec![cup]),
        ("15", vec![cup]),
        ("..", vec![cup, mug]),
        ("20..10", vec![]),
    ] {
        assert_eq!(found(&format!("price={price}")).await, expected, "{price}");
    }
    assert_eq!(found("price=..15&options=Size:L").await, [cup]);
    assert_eq!(found("price=16..&options=Size:L").await, [mug]);
    assert_eq!(found("price=16..20&options=Size:S").await, NOTHING);
    assert_eq!(found("price=&sort=lowest_price").await.len(), 3);
}

#[sqlx::test]
async fn a_wrong_price_is_explained(db: PgPool) {
    let shop = open_shop(&db).await;
    ready(&shop).await;
    for price in [
        "x",
        "1..x",
        "1,5",
        "1.1234567",
        "1e3",
        "1...2",
        "99999999999999999999",
    ] {
        for what in ["products", "filters"] {
            let address = format!("/search/{what}?channel=web&price={price}");
            let (status, answer) = shop.get(None, &address).await;
            assert_eq!(status, 422, "{price}: {answer}");
            let problem = &answer["problems"][0];
            assert_eq!(problem["field"], "price");
            assert_eq!(problem["code"], "invalid");
        }
    }
}

#[sqlx::test]
async fn the_filters_have_the_range_of_prices(db: PgPool) {
    let shop = open_shop(&db).await;
    let mug = sizes(&shop, "Mug", &[("S", Some("12")), ("L", Some("18"))]).await;
    sizes(&shop, "Cup", &[("S", Some("30")), ("L", Some("15.5"))]).await;
    sizes(&shop, "Jug", &[("L", None)]).await;
    category(&shop, "Mugs", None, &[mug]).await;
    ready(&shop).await;
    for (fields, expected) in [
        ("", "2 from 12.00 to 30.00"),
        ("&category=1", "1 from 12.00 to 18.00"),
        ("&options=Size:L", "2 from 15.50 to 18.00"),
        ("&words=jug", "none"),
        ("&words=nothing", "none"),
        // Its own filter does not count.
        ("&price=16..20", "2 from 12.00 to 30.00"),
        ("&price=16..20&options=Size:L", "2 from 15.50 to 18.00"),
    ] {
        let found = range(&shop, &format!("channel=web{fields}")).await;
        assert_eq!(found, expected, "{fields}");
    }
    let address = "/search/filters?channel=web&price=16..20";
    let (_, answer) = shop.get(None, address).await;
    assert_eq!(answer["products"], 1);
    let values = &answer["options"][0]["values"];
    assert_eq!(
        (&values[0]["value"], &values[0]["products"]),
        (&json!("L"), &json!(1))
    );
    assert_eq!(values.as_array().unwrap().len(), 1);
}

/// FR-010.
#[sqlx::test]
async fn nobody_sees_a_future_price(db: PgPool) {
    let shop = open_shop(&db).await;
    sizes(&shop, "Mug", &[("S", Some("12"))]).await;
    let sale = shop.price_list(1, (hours(5), None)).await;
    shop.in_list(sale, "MUG-S", 1, Some("7")).await;
    let draft = shop.price_list(1, (None, None)).await;
    shop.in_list(draft, "MUG-S", 1, Some("6")).await;
    ready(&shop).await;
    assert_eq!(list(&shop, "channel=web").await, ["Mug 12.00 EUR"]);
    assert_eq!(list(&shop, "channel=web&price=..11").await, NOTHING);
    assert_eq!(range(&shop, "channel=web").await, "1 from 12.00 to 12.00");
    let key = shop.app("catalog.view").await;
    let (_, answer) = shop.get(Some(&key), "/admin/search/products/1").await;
    assert!(!answer.to_string().contains('7'), "{answer}");
}

/// The shop is updated: the index of the version before has no prices, so nobody may read it.
#[sqlx::test]
async fn an_index_without_prices_is_not_read(db: PgPool) {
    let shop = open_shop(&db).await;
    product(&shop, "Mug", json!({})).await;
    let _indexer = ready(&shop).await;
    assert_eq!(list(&shop, "channel=web").await, ["Mug none"]);
    shop.sql("UPDATE kernel.index_state SET version = 2").await;
    for address in ["products", "filters"] {
        let (status, answer) = shop
            .get(None, &format!("/search/{address}?channel=web"))
            .await;
        assert_eq!(status, 503, "{answer}");
    }
}

/// Rounds up to whole units.
struct Whole;

impl Module for Whole {
    fn name(&self) -> &'static str {
        "whole"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["pricing"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::adjust(&UNIT_PRICE, |context, price| {
            let micros = (price.price().micros() + 999_999) / 1_000_000 * 1_000_000;
            let whole = UnitPrice::from_micros(micros, context.currency);
            Ok(price.change(whole, "whole.up"))
        })]
    }
}

/// Spec 034, story 2: a rule of another module also counts in lists.
#[sqlx::test]
async fn lists_have_the_prices_after_the_rules(db: PgPool) {
    let shop = open_shop_with(&db, vec![Box::new(Whole)]).await;
    sizes(&shop, "Shirt", &[("S", Some("9.2")), ("L", Some("9.8"))]).await;
    sizes(&shop, "Cap", &[("S", Some("9.9")), ("L", Some("10.1"))]).await;
    let _indexer = ready(&shop).await;
    let sorted = list(&shop, "channel=web&sort=highest_price").await;
    // The variants of the shirt cost the same now. Both products do, so the order of the IDs counts.
    let mut both = sorted.clone();
    both.sort();
    assert_eq!(both, ["Cap 10.00 EUR+", "Shirt 10.00 EUR"]);
    assert_eq!(list(&shop, "channel=web&price=10").await.len(), 2);
    assert_eq!(list(&shop, "channel=web&price=..9.99").await, NOTHING);
    assert_eq!(
        list(&shop, "channel=web&price=11").await,
        ["Cap 10.00 EUR+"]
    );
    assert_eq!(range(&shop, "channel=web").await, "2 from 10.00 to 11.00");
}
