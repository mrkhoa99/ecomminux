//! Setting and reading prices, and finding missing ones. Written from the spec, before the code. Needs PostgreSQL,
//! see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddMarket, EditProduct, SetOffers, SetProductState};
use pricing::api::base_prices;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, euro, mistake, mistakes, shop, yen};

// Story 1

#[sqlx::test]
async fn a_variant_has_a_price_in_each_market(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "XL"]).await;
    let (other, others) = shop.product(&["MUG"]).await;
    let (status, answer) = shop
        .set("1", json!([{"variant": others[0], "price": euro("5")}]))
        .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(shop.prices(&product).await, [""; 0]);

    let prices = json!([{"variant": ids[1], "price": euro("21.9")},
        {"variant": ids[0], "price": euro("19.90")}]);
    let (status, answer) = shop.set("1", prices).await;
    assert_eq!(status, 200, "{answer}");
    // In the order of the request.
    assert_eq!(answer["prices"][0]["variant"], json!(ids[1]));
    assert_eq!(answer["prices"][1]["variant"], json!(ids[0]));
    let prices = json!([{"variant": ids[0], "price": yen("3200")}]);
    assert_eq!(shop.set("2", prices).await.0, 200);
    let all = ["S 1 19.90 EUR", "S 2 3200 JPY", "XL 1 21.90 EUR"];
    assert_eq!(shop.prices(&product).await, all);
    assert_eq!(shop.prices(&other).await, ["MUG 1 5.00 EUR"]);

    let (_, read) = shop.get(&format!("/products/{product}/base-prices")).await;
    let versions = [&read["variants"][1], &read["variants"][0]];
    let versions = versions.map(|variant| &variant["prices"][0]["version"]);
    let saved = [0, 1].map(|n| &answer["prices"][n]["version"]);
    assert_eq!(versions, saved);
    let changes = [&others[0], &ids[1], &ids[0], &ids[0]];
    let changes = changes.map(|id| format!("{id} base_price_changed"));
    assert_eq!(shop.changes().await, changes);
}

#[sqlx::test]
async fn a_unit_price_is_exact(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["SCREW", "HOUSE", "GIFT"]).await;
    let prices = json!([{"variant": ids[0], "price": euro("0.0125")},
        {"variant": ids[1], "price": euro("1000000000000")},
        {"variant": ids[2], "price": euro("0")}]);
    let (status, answer) = shop.set("1", prices).await;
    assert_eq!(status, 200, "{answer}");
    let expected = [
        "SCREW 1 0.0125 EUR",
        "HOUSE 1 1000000000000.00 EUR",
        "GIFT 1 0.00 EUR",
    ];
    assert_eq!(shop.prices(&product).await, expected);
}

#[sqlx::test]
async fn every_mistake_is_named_and_nothing_is_saved(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["A", "B", "C", "D"]).await;
    let prices = json!([{"variant": ids[0], "price": yen("5")},
        {"variant": ids[1], "price": euro("-0.01")},
        {"variant": ids[2], "price": euro("1000000000000.000001")},
        {"variant": "999", "price": euro("5")},
        {"variant": ids[3], "price": euro("5")},
        {"variant": ids[3], "price": euro("6")}]);
    let (status, answer) = shop.set("1", prices).await;
    assert_eq!(status, 422);
    let expected = [
        mistake("prices[0].price", "wrong_currency"),
        mistake("prices[1].price", "negative"),
        mistake("prices[2].price", "too_large"),
        mistake("prices[3].variant", "unknown"),
        mistake("prices[5].variant", "repeated"),
    ];
    assert_eq!(mistakes(&answer), expected);

    let one = json!([{"variant": ids[0], "price": euro("5")}]);
    let (status, answer) = shop.set("9", one).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec![mistake("market", "unknown")])
    );
    let exact = json!([{"variant": ids[0], "price": euro("0.0000001")}]);
    assert_eq!(shop.set("1", exact).await.0, 422);
    let many: Vec<_> = (0..1001)
        .map(|n| json!({"variant": n.to_string(), "price": euro("5")}))
        .collect();
    for wrong in [json!([]), json!(many)] {
        let (status, answer) = shop.set("1", wrong).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![mistake("prices", "invalid")])
        );
    }
    let (_, answer) = shop.set("1", json!(many[..1000])).await;
    assert_eq!(mistakes(&answer).len(), 20);
    assert_eq!(shop.prices(&product).await, [""; 0]);
    assert_eq!(shop.changes().await, [""; 0]);
}

#[sqlx::test]
async fn nobody_overwrites_a_change_that_they_have_not_seen(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["A", "B"]).await;
    let id = &ids[0];
    let set = async |price: Value, version: &Value| {
        let mut one = json!({"variant": id, "price": price});
        if !version.is_null() {
            one["version"] = version.clone();
        }
        shop.set("1", json!([one])).await
    };
    let none = Value::Null;
    let (_, first) = set(euro("1"), &none).await;
    let first = first["prices"][0]["version"].clone();
    let (status, answer) = set(euro("2"), &none).await;
    assert_eq!((status, &answer["code"]), (409, &json!("conflict")));
    let (status, second) = set(euro("2"), &first).await;
    assert_eq!(status, 200);
    let second = second["prices"][0]["version"].clone();
    assert_ne!(first, second);
    assert_eq!(set(euro("3"), &first).await.0, 409);
    assert_eq!(set(json!(null), &first).await.0, 409);
    // None is saved if one has changed.
    let both = json!([{"variant": ids[1], "price": euro("7")},
        {"variant": id, "price": euro("3"), "version": first}]);
    assert_eq!(shop.set("1", both).await.0, 409);
    assert_eq!(shop.prices(&product).await, ["A 1 2.00 EUR"]);

    // The same price again is not a change.
    let count = shop.changes().await.len();
    let (status, same) = set(euro("2.000"), &second).await;
    assert_eq!((status, &same["prices"][0]["version"]), (200, &second));
    assert_eq!(shop.changes().await.len(), count);

    let (status, gone) = set(json!(null), &second).await;
    assert_eq!((status, &gone["prices"][0]["version"]), (200, &none));
    assert_eq!(shop.prices(&product).await, [""; 0]);
    assert_eq!(shop.changes().await.len(), count + 1);
    // Removing nothing is not a change either.
    assert_eq!(set(json!(null), &none).await.0, 200);
    assert_eq!(shop.changes().await.len(), count + 1);
    // A price that comes back is a new one.
    let (_, third) = set(euro("2"), &none).await;
    assert_ne!(third["prices"][0]["version"], second);
    assert_eq!(set(euro("3"), &second).await.0, 409);
}

#[sqlx::test]
async fn an_archived_variant_keeps_its_price(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["A", "B"]).await;
    let archive =
        json!({"id": product, "version": "2", "variants": [{"id": ids[0], "archived": true}]});
    shop.run::<EditProduct>(archive).await.unwrap();
    let price = json!([{"variant": ids[0], "price": euro("5")}]);
    assert_eq!(shop.set("1", price).await.0, 200);
    assert_eq!(shop.prices(&product).await, ["A 1 5.00 EUR"]);
    let (status, _) = shop.get("/products/999/base-prices").await;
    assert_eq!(status, 404);
}

#[sqlx::test]
async fn other_modules_see_a_missing_price(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B", "C"]).await;
    let prices = json!([{"variant": ids[0], "price": euro("0")},
        {"variant": ids[2], "price": euro("7.5")}]);
    shop.set("1", prices).await;
    let ids: Vec<i64> = ids.iter().map(|id| id.parse().unwrap()).collect();
    let asked = [ids[2], ids[1], ids[0], 999, ids[2]];
    let prices = base_prices(shop.database.read(), 1, &asked).await.unwrap();
    let prices: Vec<_> = prices
        .iter()
        .map(|price| price.map_or("none".to_owned(), |price| price.to_string()))
        .collect();
    assert_eq!(prices, ["7.50 EUR", "none", "0.00 EUR", "none", "7.50 EUR"]);
    let prices = base_prices(shop.database.read(), 2, &asked).await.unwrap();
    assert_eq!(prices, [None; 5]);
}

// Story 2

async fn offer(shop: &Shop, place: &str, id: &str, product: &str, offered: &str) {
    let json = json!({place: id, "products": [product], "offered": offered});
    shop.run::<SetOffers>(json).await.unwrap();
}

#[sqlx::test]
async fn what_could_be_sold_without_a_price_is_missing(db: PgPool) {
    let shop = shop(&db).await;
    let (shirt, shirts) = shop.product(&["S", "M", "L"]).await;
    let (mug, _) = shop.product(&["MUG"]).await;
    assert_eq!(shop.missing("1").await, ["S", "M", "L", "MUG"]);
    let price = json!([{"variant": shirts[1], "price": euro("0")}]);
    shop.set("1", price).await;
    assert_eq!(shop.missing("1").await, ["S", "L", "MUG"]);
    assert_eq!(shop.missing("2").await, ["S", "M", "L", "MUG"]);

    let archive =
        json!({"id": shirt, "version": "2", "variants": [{"id": shirts[0], "archived": true}]});
    shop.run::<EditProduct>(archive).await.unwrap();
    assert_eq!(shop.missing("1").await, ["L", "MUG"]);
    offer(&shop, "market", "1", &mug, "no").await;
    assert_eq!(shop.missing("1").await, ["L"]);
    // One channel of the market is enough.
    offer(&shop, "channel", "eu_web", &mug, "yes").await;
    assert_eq!(shop.missing("1").await, ["L", "MUG"]);
    offer(&shop, "channel", "eu_web", &shirt, "no").await;
    assert_eq!(shop.missing("1").await, ["MUG"]);
    // The module with its delivery kind is not in the project any more.
    let gone = "UPDATE catalog.variant SET delivery = $1 WHERE sku = 'MUG'";
    for (delivery, missing) in [("by_drone", vec![]), ("shipped", vec!["MUG"])] {
        sqlx::query(gone).bind(delivery).execute(&db).await.unwrap();
        assert_eq!(shop.missing("1").await, missing);
    }
    let draft = json!({"id": mug, "version": "2", "state": "draft"});
    shop.run::<SetProductState>(draft).await.unwrap();
    assert_eq!(shop.missing("1").await, [""; 0]);
    assert_eq!(shop.get("/markets/9/missing-prices").await.0, 404);
}

#[sqlx::test]
async fn a_market_without_a_channel_has_its_own_setting(db: PgPool) {
    let shop = shop(&db).await;
    let (mug, _) = shop.product(&["MUG"]).await;
    shop.product(&["CUP"]).await;
    for (code, offers_all) in [("us", true), ("uk", false)] {
        let market =
            json!({"code": code, "name": code, "currency": "USD", "offers_all": offers_all});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    assert_eq!(shop.missing("3").await, ["MUG", "CUP"]);
    assert_eq!(shop.missing("4").await, [""; 0]);
    offer(&shop, "market", "3", &mug, "no").await;
    offer(&shop, "market", "4", &mug, "yes").await;
    assert_eq!(shop.missing("3").await, ["CUP"]);
    assert_eq!(shop.missing("4").await, ["MUG"]);
}

#[sqlx::test]
async fn missing_prices_come_in_pages(db: PgPool) {
    let shop = shop(&db).await;
    let skus: Vec<_> = (0..25).map(|n| format!("V{n:02}")).collect();
    let (product, ids) = shop
        .product(&skus.iter().map(String::as_str).collect::<Vec<_>>())
        .await;
    // Every third one has a price.
    let priced: Vec<_> = ids
        .iter()
        .step_by(3)
        .map(|id| json!({"variant": id, "price": euro("1")}))
        .collect();
    shop.set("1", json!(priced)).await;
    let mut found = Vec::new();
    let mut after = String::new();
    loop {
        let address = format!("/markets/1/missing-prices?limit=4{after}");
        let (_, page) = shop.get(&address).await;
        let items = page["items"].as_array().unwrap();
        assert!(items.len() <= 4);
        for item in items {
            assert_eq!(item["product"], json!(product));
            found.push(item["variant"].as_str().unwrap().to_owned());
        }
        let Some(next) = page["next"].as_str() else {
            break;
        };
        assert_eq!(items.len(), 4);
        after = format!("&after={next}");
    }
    let expected: Vec<_> = ids
        .iter()
        .enumerate()
        .filter(|(n, _)| n % 3 != 0)
        .map(|(_, id)| id.clone())
        .collect();
    assert_eq!(found, expected);
}

/// The list compares 5,000 variants at once.
#[sqlx::test]
async fn the_only_missing_prices_are_far_apart(db: PgPool) {
    let shop = shop(&db).await;
    let sql = "INSERT INTO catalog.product (name, description, state) VALUES ('Many', '', 'active');
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, 1, 'V' || n, 'v' || n, 'shipped', false, ARRAY[n] FROM generate_series(1, 10002) n;
         INSERT INTO pricing.base_price (variant_id, market_id, micros, currency)
         SELECT n, 1, 5000000, 'EUR' FROM generate_series(1, 10002) n
         WHERE n NOT IN (1, 5000, 5001, 10001, 10002)";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    let missing = ["V1", "V5000", "V5001", "V10001", "V10002"];
    assert_eq!(shop.missing("1").await, missing);
}
