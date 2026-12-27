//! Who may do what, and the exact answers of the contract. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{euro, shop};

/// FR-008.
#[sqlx::test]
async fn prices_have_their_own_permissions(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S"]).await;
    let view = shop.app(&["pricing.view"]).await;
    let edit = shop.app(&["pricing.edit"]).await;
    let catalog = shop.app(&["catalog.view", "catalog.edit"]).await;
    let price = json!({"prices": [{"variant": ids[0], "price": euro("5")}]}).to_string();
    let line = json!({"sku": "S", "prices": {}}).to_string();
    let one = format!("/products/{product}/base-prices");
    let (json, lines) = ("application/json", "application/jsonl");
    let requests = [
        ("GET", one.as_str(), json, "", &view),
        ("GET", "/markets/1/missing-prices", json, "", &view),
        ("PUT", "/markets/1/base-prices", json, price.as_str(), &edit),
        ("POST", "/base-prices", lines, line.as_str(), &edit),
    ];
    for (method, address, kind, body, allowed) in requests {
        let send = |key| shop.send(key, method, address, kind, body.to_owned());
        assert_eq!(send(None).await.0, 401, "{address}");
        for key in [&view, &edit, &catalog] {
            let expected = if key == allowed { 200 } else { 403 };
            assert_eq!(send(Some(key)).await.0, expected, "{method} {address}");
        }
    }
}

#[sqlx::test]
async fn the_answers_are_as_in_the_contract(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["TS-S", "TS-M"]).await;
    let (status, saved) = shop
        .set("1", json!([{"variant": ids[0], "price": euro("19.9")}]))
        .await;
    let version = saved["prices"][0]["version"].clone();
    assert!(version.is_string());
    let expected = json!({"prices": [{"variant": ids[0], "version": version}]});
    assert_eq!((status, saved), (200, expected));
    let (_, read) = shop.get(&format!("/products/{product}/base-prices")).await;
    let expected = json!({"variants": [
        {"id": ids[0], "sku": "TS-S", "prices": [
            {"market": "1", "price": {"amount": "19.90", "currency": "EUR"}, "version": version}]},
        {"id": ids[1], "sku": "TS-M", "prices": []},
    ]});
    assert_eq!(read, expected);
    let (_, missing) = shop.get("/markets/1/missing-prices").await;
    let expected = json!({
        "items": [{"variant": ids[1], "product": product, "sku": "TS-M"}], "next": null,
    });
    assert_eq!(missing, expected);
    let file = [
        json!({"sku": "TS-M", "prices": {"eu": euro("21.90")}}),
        json!({"sku": "NO", "prices": {}}),
    ];
    let (answers, end) = shop.load(&file).await;
    let added = json!({"line": 1, "key": "TS-M", "result": "added", "id": ids[1]});
    assert_eq!(answers[0], added);
    assert_eq!(
        (&answers[1]["key"], &answers[1]["code"]),
        (&json!("NO"), &json!("invalid_input"))
    );
    let expected = json!({"added": 1, "changed": 0, "unchanged": 0, "refused": 1});
    assert_eq!(end, expected);
}
