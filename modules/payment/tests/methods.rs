//! Story 3: what a market offers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{WithBank, mistakes, shop_with};

fn method(provider: &str, name: &str) -> Value {
    json!({"provider": provider, "name": name, "instructions": null, "days": null})
}

#[sqlx::test]
async fn buyers_see_what_staff_have_chosen(db: PgPool) {
    let shop = shop_with(&db, |bank| vec![Box::new(WithBank(bank))]).await;
    // Nothing is on by itself.
    assert_eq!(shop.offered("eu").await, json!([]));
    assert_eq!(shop.get("/markets/1").await.0, 404);
    let known = json!({"providers": [
        {"provider": "test", "description": "Takes no money. For trying the shop", "test": true},
        {"provider": "test_hold", "description": "Takes no money. For trying to capture it later", "test": true},
        {"provider": "cash_on_delivery", "description": "The buyer pays at the door. Staff mark the money as received", "test": false},
        {"provider": "bank_transfer", "description": "The buyer sends the money to a bank account. Staff mark it as received", "test": false},
        {"provider": "bank", "description": "A bank that fails on purpose", "test": false},
    ]});
    assert_eq!(shop.get("/providers").await, (200, known));

    let methods = json!([method("test", "Test card"), method("bank", "Bank card")]);
    let saved = shop.put("/markets/1", &json!({"methods": methods})).await;
    assert_eq!(saved, (200, json!({"version": "1"})));
    let expected = json!({"market": "1", "version": "1", "methods": methods});
    assert_eq!(shop.get("/markets/1").await, (200, expected));
    let offered = json!([
        {"provider": "test", "name": "Test card", "test": true, "later": null},
        {"provider": "bank", "name": "Bank card", "test": false, "later": null},
    ]);
    assert_eq!(shop.offered("eu").await, offered);
    assert_eq!(shop.offered("jp").await, json!([]));

    // The same again is no change, another order is one.
    let same = json!({"version": "1", "methods": methods});
    let saved = shop.put("/markets/1", &same).await;
    assert_eq!(saved, (200, json!({"version": "1"})));
    let turned = json!({"version": "1", "methods": [methods[1], methods[0]]});
    let saved = shop.put("/markets/1", &turned).await;
    assert_eq!(saved, (200, json!({"version": "2"})));
    assert_eq!(shop.offered("eu").await, json!([offered[1], offered[0]]));
    let empty = json!({"version": "2", "methods": []});
    assert_eq!(shop.put("/markets/1", &empty).await.0, 200);
    assert_eq!(shop.offered("eu").await, json!([]));
    assert_eq!(
        shop.changes().await,
        ["market 1 created", "market 1 edited", "market 1 edited"]
    );

    assert_eq!(shop.send("", "GET", "/channels/9", None).await.0, 404);
    shop.sql("UPDATE catalog.channel SET open = false").await;
    assert_eq!(shop.send("", "GET", "/channels/eu", None).await.0, 404);
}

#[sqlx::test]
async fn wrong_methods(db: PgPool) {
    let shop = shop_with(&db, |bank| vec![Box::new(WithBank(bank))]).await;
    let bank = method("bank", "Card");
    let many = vec![bank.clone(); 21];
    let long = "é".repeat(101);
    for (market, methods, expected) in [
        (9, json!([bank]), &["market unknown"][..]),
        (1, json!(many), &["methods too_many"]),
        (
            1,
            json!([bank, method("nobody", ""), bank]),
            &[
                "methods[1].provider unknown",
                "methods[1].name invalid",
                "methods[2].provider repeated",
            ],
        ),
        (
            1,
            json!([method("bank", " ")]),
            &["methods[0].name invalid"],
        ),
        (
            1,
            json!([method("bank", &long)]),
            &["methods[0].name invalid"],
        ),
        (
            1,
            json!([method("bank", "a\nb")]),
            &["methods[0].name invalid"],
        ),
    ] {
        let address = format!("/markets/{market}");
        let (status, answer) = shop.put(&address, &json!({"methods": methods})).await;
        assert_eq!(status, 422, "{answer}");
        assert_eq!(mistakes(&answer), expected);
    }
    let body = |version: Option<&str>, name: &str| json!({"version": version, "methods": [method("bank", name)]});
    assert_eq!(shop.put("/markets/1", &body(Some("1"), "a")).await.0, 404);
    let long = "é".repeat(100);
    assert_eq!(shop.put("/markets/1", &body(None, &long)).await.0, 200);
    assert_eq!(shop.put("/markets/1", &body(None, "b")).await.0, 409);
    // The spaces around a name are not a part of it.
    assert_eq!(shop.put("/markets/1", &body(Some("1"), " c ")).await.0, 200);
    assert_eq!(shop.offered("eu").await[0]["name"], "c");
    assert_eq!(shop.put("/markets/1", &body(Some("1"), "d")).await.0, 409);
    let viewer = shop.app(&["payment.view"]).await;
    let body = body(Some("2"), "d");
    let (status, _) = shop.send(&viewer, "PUT", "/markets/1", Some(&body)).await;
    assert_eq!(status, 403);
}

/// Staff can still change the other methods.
#[sqlx::test]
async fn a_provider_that_is_gone(db: PgPool) {
    let with = shop_with(&db, |bank| vec![Box::new(WithBank(bank))]).await;
    let methods = json!([method("bank", "Card"), method("test", "Test")]);
    let first = json!({"methods": methods});
    assert_eq!(with.put("/markets/1", &first).await.0, 200);

    let without = shop_with(&db, |_| Vec::new()).await;
    let offered = without.offered("eu").await;
    assert_eq!(
        offered,
        json!([{"provider": "test", "name": "Test", "test": true, "later": null}])
    );
    let renamed =
        json!({"version": "1", "methods": [method("bank", "Card"), method("test", "Try")]});
    assert_eq!(without.put("/markets/1", &renamed).await.0, 200);
    assert_eq!(without.offered("eu").await[0]["name"], "Try");
    let other = json!({"methods": [method("bank", "Card")]});
    let (_, answer) = without.put("/markets/2", &other).await;
    assert_eq!(mistakes(&answer), ["methods[0].provider unknown"]);
}
