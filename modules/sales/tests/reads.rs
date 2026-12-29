//! Story 3: who can read an order, and what it shows. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddChannel, AddLanguage, CreateProduct, EditLanguage, EditProduct, SetProductState,
    SetSpecialValues,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, body, euro, placed, read_own, shop, viewer};

/// The product gets another name and price, and then goes away.
#[sqlx::test]
async fn an_order_stays_as_it_was(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    let number = placed(&shop, ANNA, "35.00").await;
    let before = read_own(&shop, ANNA, &number).await;
    assert_eq!(before.1["lines"][0]["name"], "SHIRT");

    shop.price(&shirt, "99", json!("1")).await;
    let edit = json!({"id": "1", "version": "2", "name": "Blouse"});
    shop.run::<EditProduct>(edit).await.unwrap();
    let sql = "SELECT name FROM catalog.product";
    assert_eq!(shop.texts(sql).await, ["Blouse"]);
    assert_eq!(read_own(&shop, ANNA, &number).await, before);
    let archive = json!({"id": "1", "version": "3", "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    shop.run::<shipping::api::EditMethod>(
        json!({"id": "1", "version": "1", "name": "By bike", "rates": [{"price": euro("9")}]}),
    )
    .await
    .unwrap();
    assert_eq!(read_own(&shop, ANNA, &number).await, before);
}

/// The names and options come from the right product and variant.
#[sqlx::test]
async fn options_of_the_lines(db: PgPool) {
    let shop = shop(&db).await;
    let variant = |sku: &str, size: &str| json!({"sku": sku, "values": {"Size": size}});
    let product = json!({"name": "Shirt", "options": [{"name": "Size", "values": ["S", "M"]}], "variants": [variant("S-S", "S"), variant("S-M", "M")]});
    let id = shop.run::<CreateProduct>(product).await.unwrap().id;
    let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
    shop.run::<SetProductState>(active).await.unwrap();
    let mug = shop.sold("MUG", "1", json!({})).await;
    let ids = "SELECT id::text FROM catalog.variant WHERE product_id = 1 ORDER BY id";
    let [small, medium] = shop.texts(ids).await.try_into().unwrap();
    for (variant, price) in [(&small, "10"), (&medium, "20")] {
        shop.price(variant, price, Value::Null).await;
        let changes = json!([{"variant": variant, "change": 5}]);
        let stock = json!({"id": "1", "changes": changes, "reason": "other"});
        shop.run::<inventory::api::CorrectStock>(stock)
            .await
            .unwrap();
    }
    for variant in [&medium, &mug, &small] {
        shop.put_in(ANNA, variant, 1).await;
    }
    shop.to_paris(ANNA).await;
    let number = placed(&shop, ANNA, "36.00").await;
    let (_, order) = read_own(&shop, ANNA, &number).await;
    let lines = order["lines"].as_array().unwrap().iter();
    let lines =
        lines.map(|line| json!([line["sku"], line["name"], line["options"], line["total"]]));
    let expected = [
        json!(["S-M", "Shirt", {"Size": "M"}, euro("20.00")]),
        json!(["MUG", "MUG", {}, euro("1.00")]),
        json!(["S-S", "Shirt", {"Size": "S"}, euro("10.00")]),
    ];
    assert_eq!(lines.collect::<Vec<_>>(), expected);
}

/// The name is that of the channel, in the main language.
#[sqlx::test]
async fn the_name_that_the_buyer_has_seen(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    // French is first, but English is the main one.
    for (code, name) in [("fr", "French"), ("en", "English")] {
        let language = json!({"code": code, "name": name});
        shop.run::<AddLanguage>(language).await.unwrap();
    }
    let main = json!({"id": "2", "version": "1", "main": true});
    shop.run::<EditLanguage>(main).await.unwrap();
    let channel = json!({"market": "1", "code": "eu_app", "name": "App"});
    shop.run::<AddChannel>(channel).await.unwrap();
    let open = "UPDATE catalog.channel SET open = true";
    sqlx::raw_sql(open).execute(&db).await.unwrap();
    for (channel, language, name) in [
        ("eu_web", Value::Null, "Shirt of the web"),
        ("eu_app", Value::Null, "Shirt of the app"),
        ("eu_app", json!("fr"), "Chemise"),
    ] {
        let own = json!({"id": "1", "channel": channel, "language": language, "name": name});
        shop.run::<SetSpecialValues>(own).await.unwrap();
    }
    for (method, address, body) in [
        (
            "POST",
            "cart/channels/eu_app/lines",
            json!({"variant": shirt, "quantity": 1}),
        ),
        (
            "PUT",
            "checkout/channels/eu_app/address",
            json!({"country": "FR"}),
        ),
        (
            "PUT",
            "checkout/channels/eu_app/shipping_method",
            json!({"method": "standard"}),
        ),
    ] {
        let (status, answer) = shop.send(ANNA, method, address, body).await;
        assert_eq!(status, 200, "{answer}");
    }
    let (status, answer) = shop
        .send(ANNA, "POST", "sales/channels/eu_app/orders", body("35.00"))
        .await;
    assert_eq!(status, 200, "{answer}");
    let (_, order) = read_own(&shop, ANNA, answer["number"].as_str().unwrap()).await;
    assert_eq!(order["channel"], "eu_app");
    assert_eq!(order["lines"][0]["name"], "Shirt of the app");
}

#[sqlx::test]
async fn who_can_read(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let mut numbers = Vec::new();
    for guest in [ANNA, BEN, ANNA] {
        shop.put_in(guest, &shirt, 1).await;
        shop.to_paris(guest).await;
        numbers.push(placed(&shop, guest, "35.00").await);
    }
    // As people type it.
    let typed = numbers[0].replace('-', "").to_lowercase();
    assert_eq!(read_own(&shop, ANNA, &typed).await.1["id"], "1");

    // An order of somebody else is like one that does not exist.
    let (status, mut other) = read_own(&shop, BEN, &numbers[0]).await;
    let (_, mut none) = read_own(&shop, BEN, "222-222-222").await;
    assert_eq!(status, 404);
    for answer in [&mut other, &mut none] {
        answer["request_id"].take();
    }
    assert_eq!(other, none);
    let (status, _) = read_own(&shop, BEN, "1").await;
    assert_eq!(status, 404);

    let key = viewer(&shop).await;
    let staff = async |address: &str| {
        let who = Some(("Authorization", key.as_str()));
        shop.request(who, "GET", address, None, &Value::Null).await
    };
    let (_, mut own) = read_own(&shop, BEN, &numbers[1]).await;
    let to_pay = own.as_object_mut().unwrap().remove("to_pay");
    assert_eq!(to_pay, Some(Value::Null), "only for the buyer");
    assert_eq!(staff("admin/sales/orders/2").await, (200, own));
    assert_eq!(staff("admin/sales/orders/9").await.0, 404);
    let (status, list) = staff("admin/sales/orders?limit=2").await;
    assert_eq!(status, 200);
    let ids = |list: &Value| {
        let items = list["items"].as_array().unwrap().iter();
        items
            .map(|order| order["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&list), ["3", "2"]);
    // The list has no addresses.
    assert_eq!(
        (&list["items"][0]["address"], &list["items"][0]["number"]),
        (&Value::Null, &json!(numbers[2]))
    );
    let next = format!(
        "admin/sales/orders?limit=2&after={}",
        list["next"].as_str().unwrap()
    );
    assert_eq!(ids(&staff(&next).await.1), ["1"]);

    let app = shop.app("curious").await;
    let app = format!("Bearer {app}");
    for address in ["admin/sales/orders", "admin/sales/orders/1"] {
        assert_eq!(shop.send(ANNA, "GET", address, Value::Null).await.0, 401);
        let who = Some(("Authorization", app.as_str()));
        assert_eq!(
            shop.request(who, "GET", address, None, &Value::Null)
                .await
                .0,
            403
        );
    }
}

/// Also if no price is left.
#[sqlx::test]
async fn a_currency_with_an_order_stays(db: PgPool) {
    let shop = shop(&db).await;
    shop.sold("MUG", "30", json!({})).await;
    let sql = "INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
            prices_include_tax, email, name, street, city, country, discounts, taxes)
        VALUES ('K7M2QX94T', 'x', 1, 1, 'EUR', 1, 0, 0, 1, true, 'a@b.c', 'A', 'S', 'C', 'FR', '[]', '[]');
        TRUNCATE pricing.base_price, pricing.past_price, pricing.list_price, shipping.method CASCADE";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    let version = "SELECT version FROM catalog.market WHERE id = 1";
    let version = shop.number(version).await.to_string();
    let edit = json!({"id": "1", "version": version, "currency": "CHF"});
    let refused = shop.run::<catalog::api::EditMarket>(edit).await;
    assert!(
        format!("{refused:?}").contains("orders already"),
        "{refused:?}"
    );
}
