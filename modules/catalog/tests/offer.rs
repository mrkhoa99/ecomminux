//! Where products are for sale. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddChannel, AddMarket, EditChannel, EditMarket, SetOffers};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, number, problems, shop};

/// Two open markets: 1 with the channels 1 and 2, and 2 with the channel 3.
async fn two_markets(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    for (code, currency, channels) in [
        ("eu", "EUR", vec!["web", "app"]),
        ("jp", "JPY", vec!["jp_web"]),
    ] {
        let market = json!({"code": code, "name": code, "currency": currency, "open": true});
        let market = shop.run::<AddMarket>(market).await.unwrap().id.to_string();
        for code in channels {
            let channel = json!({"code": code, "name": code, "market": market, "open": true});
            shop.run::<AddChannel>(channel).await.unwrap();
        }
    }
    shop
}

async fn active(shop: &Shop, sku: &str) -> i64 {
    let id = shop.create(book(sku)).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    id
}

async fn set(shop: &Shop, scope: &str, id: &str, products: &[i64], offered: &str) -> u32 {
    let products: Vec<_> = products.iter().map(ToString::to_string).collect();
    let json = json!({scope: id, "products": products, "offered": offered});
    shop.run::<SetOffers>(json).await.unwrap().changed
}

/// The channels that offer the product, and those where it is for sale.
async fn places(shop: &Shop, product: i64) -> (Vec<String>, Vec<String>) {
    let offers = shop.get(&format!("/products/{product}/offers")).await;
    let markets = offers["items"].as_array().unwrap().iter();
    let channels: Vec<_> = markets
        .flat_map(|m| m["channels"].as_array().unwrap())
        .collect();
    let with = |name: &str| {
        let list = channels.iter().filter(|c| c[name] == json!(true));
        list.map(|c| c["channel"].as_str().unwrap().to_owned())
            .collect()
    };
    (with("offered"), with("for_sale"))
}

fn names(codes: &[&str]) -> Vec<String> {
    codes.iter().map(ToString::to_string).collect()
}

async fn sold(shop: &Shop, channel: &str) -> Vec<i64> {
    let page = shop.get(&format!("/channels/{channel}/products")).await;
    let items = page["items"].as_array().unwrap().iter();
    items.map(|item| number(&item["id"])).collect()
}

#[sqlx::test]
async fn the_channel_comes_before_the_market(db: PgPool) {
    let shop = two_markets(&db).await;
    let id = active(&shop, "A").await;
    let offered = async || {
        let places = places(&shop, id).await;
        assert_eq!(places.0, places.1);
        // The list of each channel must say the same.
        for channel in ["web", "app", "jp_web"] {
            assert_eq!(
                !sold(&shop, channel).await.is_empty(),
                places.0.iter().any(|own| own == channel)
            );
        }
        places.0
    };
    assert_eq!(offered().await, ["web", "app", "jp_web"]);
    assert_eq!(set(&shop, "market", "1", &[id], "no").await, 1);
    assert_eq!(offered().await, ["jp_web"]);
    set(&shop, "channel", "app", &[id], "yes").await;
    assert_eq!(offered().await, ["app", "jp_web"]);
    let shown = shop.get(&format!("/products/{id}/offers")).await;
    assert_eq!(
        shown["items"][0],
        json!({"market": "1", "setting": "no", "channels": [
            {"channel": "web", "setting": "default", "offered": false, "for_sale": false},
            {"channel": "app", "setting": "yes", "offered": true, "for_sale": true},
        ]})
    );
    set(&shop, "market", "1", &[id], "yes").await;
    set(&shop, "channel", "app", &[id], "no").await;
    assert_eq!(offered().await, ["web", "jp_web"]);
    set(&shop, "channel", "app", &[id], "default").await;
    assert_eq!(offered().await, ["web", "app", "jp_web"]);
    set(&shop, "market", "1", &[id], "default").await;
    assert_eq!(offered().await, ["web", "app", "jp_web"]);
    assert_eq!(shop.version(id).await, 2);
}

#[sqlx::test]
async fn a_market_can_offer_only_chosen_products(db: PgPool) {
    let shop = two_markets(&db).await;
    let [chosen, refused, other] = [
        active(&shop, "A").await,
        active(&shop, "B").await,
        active(&shop, "C").await,
    ];
    set(&shop, "market", "2", &[chosen], "yes").await;
    set(&shop, "market", "2", &[refused], "no").await;
    assert_eq!(sold(&shop, "jp_web").await, [chosen, other]);
    let only = |chosen: bool, version: &str| {
        shop.run::<EditMarket>(json!({"id": "2", "version": version, "offers_all": chosen}))
    };
    only(false, "1").await.unwrap();
    assert_eq!(sold(&shop, "jp_web").await, [chosen]);
    let new = active(&shop, "D").await;
    assert_eq!(places(&shop, new).await.0, ["web", "app"]);
    only(true, "2").await.unwrap();
    assert_eq!(sold(&shop, "jp_web").await, [chosen, other, new]);
}

#[sqlx::test]
async fn why_a_product_is_not_for_sale(db: PgPool) {
    let shop = two_markets(&db).await;
    let id = active(&shop, "A").await;
    let edit = |market: bool, id: &str, version: &str, open: bool| {
        let field = if market { "id" } else { "channel" };
        let json = json!({field: id, "version": version, "open": open});
        let shop = &shop;
        async move {
            if market {
                shop.run::<EditMarket>(json).await.unwrap();
            } else {
                shop.run::<EditChannel>(json).await.unwrap();
            }
        }
    };
    edit(false, "web", "1", false).await;
    assert_eq!(
        places(&shop, id).await,
        (names(&["web", "app", "jp_web"]), names(&["app", "jp_web"]))
    );
    edit(true, "2", "1", false).await;
    assert_eq!(
        places(&shop, id).await,
        (names(&["web", "app", "jp_web"]), names(&["app"]))
    );
    // Staff can look at the list before the opening.
    assert_eq!(sold(&shop, "web").await, [id]);
    assert_eq!(sold(&shop, "jp_web").await, [id]);
    for state in ["draft", "archived"] {
        shop.set_state(id, state).await.unwrap();
        assert_eq!(
            places(&shop, id).await,
            (names(&["web", "app", "jp_web"]), names(&[]))
        );
        assert_eq!(sold(&shop, "web").await, [0; 0]);
    }
}

#[sqlx::test]
async fn many_products_change_together_or_not_at_all(db: PgPool) {
    let shop = two_markets(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'active' FROM generate_series(1, 1001)",
    )
    .execute(&db)
    .await
    .unwrap();
    let all: Vec<i64> = (1..=1000).collect();
    let try_set = async |json: Value| problems(shop.run::<SetOffers>(json).await);
    let wrong = json!({"market": "1", "products": ["1", "9999", "1"], "offered": "no"});
    let expected = [
        field("products[1]", "unknown"),
        field("products[2]", "repeated"),
    ];
    assert_eq!(try_set(wrong).await, expected);
    assert_eq!(places(&shop, 1).await.0, ["web", "app", "jp_web"]);
    for (scope, expected) in [
        (json!({}), field("market", "invalid")),
        (
            json!({"market": "1", "channel": "web"}),
            field("market", "invalid"),
        ),
        (json!({"market": "9"}), field("market", "unknown")),
        (json!({"channel": "9"}), field("channel", "unknown")),
    ] {
        let mut json = scope;
        json["products"] = json!(["1"]);
        json["offered"] = json!("no");
        assert_eq!(try_set(json).await, [expected]);
    }
    for count in [0, 1001] {
        let products: Vec<_> = (1..=count).map(|n: i64| n.to_string()).collect();
        let json = json!({"market": "1", "products": products, "offered": "no"});
        assert_eq!(try_set(json).await, [field("products", "invalid")]);
    }

    assert_eq!(set(&shop, "market", "1", &all[..10], "no").await, 10);
    // Only those that are different now are counted and recorded.
    assert_eq!(set(&shop, "market", "1", &all, "no").await, 990);
    assert_eq!(set(&shop, "market", "1", &all, "no").await, 0);
    assert_eq!(set(&shop, "market", "1", &[1, 1001], "default").await, 1);
    assert_eq!(sold(&shop, "web").await, [1, 1001]);
    assert_eq!(shop.changes(1).await, ["offers_changed", "offers_changed"]);
    assert_eq!(shop.changes(500).await, ["offers_changed"]);
}

#[sqlx::test]
async fn a_shop_without_markets(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("A")).await.unwrap().id;
    let offers = shop.get(&format!("/products/{id}/offers")).await;
    assert_eq!(offers, json!({"items": []}));
    let empty = json!({"code": "eu", "name": "EU", "currency": "EUR"});
    shop.run::<AddMarket>(empty).await.unwrap();
    let offers = shop.get(&format!("/products/{id}/offers")).await;
    let market = json!({"market": "1", "setting": "default", "channels": []});
    assert_eq!(offers, json!({"items": [market]}));
}
