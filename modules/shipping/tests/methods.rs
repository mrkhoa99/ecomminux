//! Shipping methods and weights, from the spec `041-shipping-rates`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::EditMarket;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, mistakes, shop};

#[sqlx::test]
async fn staff_add_and_change_a_method(db: PgPool) {
    let shop = shop(&db).await;
    let method = json!({"market": "1", "code": "standard", "name": " Standard ", "active": true,
        "countries": ["FR", "BE"], "only_postcodes": ["b 1", "75"], "not_postcodes": ["20-1"],
        "free_from": euro("50"),
        "rates": [{"up_to": 1000, "price": euro("4.90")}, {"price": euro("7.90")}]});
    let saved = json!({"id": "1", "version": "1"});
    assert_eq!(shop.post(&method).await, (200, saved));
    let whole = json!({"id": "1", "version": "1", "market": "1", "code": "standard", "name": "Standard",
        "active": true, "countries": ["BE", "FR"], "only_postcodes": ["75", "B1"],
        "not_postcodes": ["201"], "free_from": euro("50.00"),
        "rates": [{"up_to": 1000, "price": euro("4.90")}, {"up_to": null, "price": euro("7.90")}]});
    assert_eq!(shop.get("/methods/1").await, (200, whole.clone()));

    // What is missing is taken away.
    let edit = json!({"version": "1", "name": "Free", "rates": [{"up_to": 5, "price": euro("0")}]});
    let next = json!({"id": "1", "version": "2"});
    assert_eq!(shop.put("1", &edit).await, (200, next.clone()));
    let edited = json!({"id": "1", "version": "2", "market": "1", "code": "standard", "name": "Free",
        "active": false, "countries": [], "only_postcodes": [], "not_postcodes": [],
        "free_from": null, "rates": [{"up_to": 5, "price": euro("0.00")}]});
    assert_eq!(shop.get("/methods/1").await, (200, edited.clone()));
    assert_eq!(shop.put("1", &edit).await.0, 409);
    // The same again changes nothing.
    let mut again = edit.clone();
    again["version"] = json!("2");
    assert_eq!(shop.put("1", &again).await, (200, next));
    assert_eq!(
        shop.changes().await,
        ["method 1 created", "method 1 edited"]
    );

    // The same code in another market.
    let yen = json!({"amount": "500", "currency": "JPY"});
    let japan = json!({"market": "2", "code": "standard", "name": "J", "rates": [{"price": yen}]});
    assert_eq!(shop.post(&japan).await.0, 200);
    let (_, all) = shop.get("/methods").await;
    assert_eq!(all["items"].as_array().unwrap().len(), 2);
    let (_, europe) = shop.get("/methods?market=1").await;
    assert_eq!(europe["items"], json!([edited]));
    let (_, page) = shop.get("/methods?limit=1").await;
    assert_eq!(page["items"][0]["id"], "1");
    assert_eq!(shop.get("/methods/9").await.0, 404);
    again["version"] = json!("1");
    assert_eq!(shop.put("9", &again).await.0, 404);
}

#[sqlx::test]
async fn a_wrong_method_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    shop.add("taken", json!({})).await;
    let many: Vec<_> = (1..=51)
        .map(|n| json!({"up_to": n, "price": euro("1")}))
        .collect();
    let codes: Vec<_> = (100..201).map(|n| n.to_string()).collect();
    let yen = json!({"amount": "500", "currency": "JPY"});
    let rate = |up_to: i64| json!({"up_to": up_to, "price": euro("1")});
    let cases = [
        ("market", json!("9"), "market unknown"),
        ("code", json!(""), "code invalid"),
        ("code", json!("My code"), "code invalid"),
        ("code", json!("a".repeat(41)), "code invalid"),
        ("code", json!("taken"), "code taken"),
        ("name", json!("  "), "name required"),
        ("name", json!("é".repeat(101)), "name too_long"),
        ("name", json!("a\nb"), "name invalid"),
        ("countries", json!(["FR", "DE"]), "countries[1] unknown"),
        ("countries", json!(["FR", "FR"]), "countries[1] repeated"),
        ("only_postcodes", json!(codes), "only_postcodes too_many"),
        (
            "not_postcodes",
            json!(["20", " - "]),
            "not_postcodes[1] invalid",
        ),
        (
            "only_postcodes",
            json!(["1234567890123"]),
            "only_postcodes[0] invalid",
        ),
        ("only_postcodes", json!(["7é"]), "only_postcodes[0] invalid"),
        ("free_from", euro("0"), "free_from invalid"),
        ("free_from", yen.clone(), "free_from wrong_currency"),
        ("rates", json!([]), "rates invalid"),
        ("rates", json!(many), "rates invalid"),
        (
            "rates",
            json!([{"price": euro("-1")}]),
            "rates[0].price invalid",
        ),
        (
            "rates",
            json!([{"price": yen}]),
            "rates[0].price wrong_currency",
        ),
        (
            "rates",
            json!([{"price": euro("1")}, rate(5)]),
            "rates[0].up_to required",
        ),
        ("rates", json!([rate(5), rate(5)]), "rates[1].up_to invalid"),
        ("rates", json!([rate(0)]), "rates[0].up_to invalid"),
        (
            "rates",
            json!([rate(1_000_000_001)]),
            "rates[0].up_to invalid",
        ),
    ];
    for (field, value, expected) in cases {
        let mut method = json!({"market": "1", "code": "new", "name": "New", "rates": [rate(9)]});
        method[field] = value;
        let (status, answer) = shop.post(&method).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{method}"
        );
        // An edit has the same rules, but no market and code.
        if field != "market" && field != "code" {
            method["version"] = json!("1");
            for only_new in ["market", "code"] {
                method.as_object_mut().unwrap().remove(only_new);
            }
            let (status, answer) = shop.put("1", &method).await;
            assert_eq!(
                (status, mistakes(&answer)),
                (422, vec![expected.to_owned()]),
                "{method}"
            );
        }
    }
    assert_eq!(shop.changes().await.len(), 1);
    // The largest that fit.
    let method = json!({"code": "a".repeat(40), "name": "é".repeat(100), "rates": many[..50],
        "only_postcodes": codes[..100], "not_postcodes": ["123456789012"]});
    shop.add("x", method).await;
    shop.add("heavy", json!({"rates": [rate(1_000_000_000)]}))
        .await;
}

#[sqlx::test]
async fn a_method_keeps_a_country_that_left_the_market(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.add("standard", json!({"countries": ["BE"]})).await;
    let market = json!({"id": "1", "version": "1", "countries": ["FR"]});
    shop.run::<EditMarket>(market).await.unwrap();
    let edit = |countries: Value| {
        json!({"version": "1", "name": "New name", "active": true, "countries": countries,
            "rates": [{"price": euro("5")}]})
    };
    let (_, answer) = shop.put(&id, &edit(json!(["BE", "DE"]))).await;
    assert_eq!(mistakes(&answer), ["countries[1] unknown"]);
    assert_eq!(shop.put(&id, &edit(json!(["BE", "FR"]))).await.0, 200);
    let v = shop.variant("MUG", "10").await;
    let (_, answer) = shop.try_it(&[(&v, 1)], "country=BE").await;
    assert_eq!(mistakes(&answer), ["country unknown"]);
}

#[sqlx::test]
async fn staff_set_weights(db: PgPool) {
    let shop = shop(&db).await;
    let (a, b) = (shop.variant("A", "").await, shop.variant("B", "").await);
    let set = async |weights: Value| {
        let body = json!({"weights": weights});
        shop.send(&shop.key, "PUT", "/weights", Some(&body)).await
    };
    let both = json!([{"variant": b, "grams": 1}, {"variant": a, "grams": 1_000_000_000}]);
    assert_eq!(set(both.clone()).await, (200, json!({"changed": 2})));
    assert_eq!(set(both).await, (200, json!({"changed": 0})));
    let weights = format!("/weights?variants={b},{a},999");
    let expected =
        json!({"weights": [{"variant": a, "grams": 1_000_000_000}, {"variant": b, "grams": 1}]});
    assert_eq!(shop.get(&weights).await, (200, expected));
    let change = json!([{"variant": a, "grams": null}, {"variant": b, "grams": 2}]);
    assert_eq!(set(change).await, (200, json!({"changed": 2})));
    assert_eq!(
        shop.weigh(&a, Value::Null).await,
        (200, json!({"changed": 0}))
    );
    let expected = json!({"weights": [{"variant": b, "grams": 2}]});
    assert_eq!(shop.get(&weights).await, (200, expected));
    let changed = [&a, &b, &a, &b].map(|id| format!("weight {id} changed"));
    assert_eq!(shop.changes().await, changed);

    let many: Vec<_> = (0..1001)
        .map(|_| json!({"variant": a, "grams": 1}))
        .collect();
    for (weights, expected) in [
        (json!([]), "weights invalid"),
        (json!(many), "weights invalid"),
        (
            json!([{"variant": a, "grams": 0}]),
            "weights[0].grams invalid",
        ),
        (
            json!([{"variant": a, "grams": 1_000_000_001}]),
            "weights[0].grams invalid",
        ),
        (
            json!([{"variant": a, "grams": 1}, {"variant": "999", "grams": 1}]),
            "weights[1].variant unknown",
        ),
        (
            json!([{"variant": a, "grams": 1}, {"variant": a, "grams": 1}]),
            "weights[1].variant repeated",
        ),
    ] {
        let (status, answer) = set(weights).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
    assert_eq!(shop.changes().await.len(), 4);
    let many = vec!["1"; 1001].join(",");
    for (address, expected) in [
        ("/weights".to_owned(), "variants required"),
        ("/weights?variants=1,x".to_owned(), "variants invalid"),
        (format!("/weights?variants={many}"), "variants too_many"),
    ] {
        let (status, answer) = shop.get(&address).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
}

#[sqlx::test]
async fn each_action_has_its_permission(db: PgPool) {
    let shop = shop(&db).await;
    let v = shop.variant("MUG", "10").await;
    shop.add("standard", json!({})).await;
    let viewer = shop.app(&["shipping.view"]).await;
    let editor = shop.app(&["shipping.edit", "pricing.edit"]).await;
    let method = json!({"market": "1", "code": "b", "name": "B", "rates": [{"price": euro("1")}]});
    let edit = json!({"version": "1", "name": "B", "rates": [{"price": euro("1")}]});
    let weights = json!({"weights": [{"variant": v, "grams": 1}]});
    for (method, address, body) in [
        ("POST", "/methods", &method),
        ("PUT", "/methods/1", &edit),
        ("PUT", "/weights", &weights),
    ] {
        assert_eq!(shop.send(&viewer, method, address, Some(body)).await.0, 403);
        assert_eq!(shop.send(&editor, method, address, Some(body)).await.0, 200);
    }
    let try_it = format!("/markets/1/rates?lines={v}:1&country=FR");
    for address in ["/methods", "/methods/1", "/weights?variants=1", &try_it] {
        assert_eq!(
            shop.send(&viewer, "GET", address, None).await.0,
            200,
            "{address}"
        );
        assert_eq!(
            shop.send(&editor, "GET", address, None).await.0,
            403,
            "{address}"
        );
    }
}

#[sqlx::test]
async fn a_currency_with_a_method_stays(db: PgPool) {
    let shop = shop(&db).await;
    let change = |version: &str, currency: &str| {
        shop.run::<EditMarket>(json!({"id": "1", "version": version, "currency": currency}))
    };
    change("1", "CHF").await.unwrap();
    change("2", "EUR").await.unwrap();
    let method = json!({"market": "1", "code": "standard", "name": "Standard",
        "rates": [{"price": euro("4.90")}]});
    assert_eq!(shop.post(&method).await.0, 200);
    let refused = change("3", "CHF").await.unwrap_err();
    assert_eq!(refused.kind(), "invalid_input");
}
