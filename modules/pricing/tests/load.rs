//! Loading files of prices. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, mistake, mistakes, shop, yen};

fn results(answers: &[Value]) -> Vec<&str> {
    answers
        .iter()
        .map(|answer| answer["result"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn a_file_sets_the_prices_that_it_contains(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M", "L"]).await;
    let staff = json!([{"variant": ids[2], "price": euro("9")}]);
    shop.set("1", staff).await;
    let file = [
        json!({"sku": "S", "prices": {"eu": euro("19.90"), "jp": yen("3200")}}),
        json!({"sku": " m ", "prices": {"jp": yen("3300")}}),
        json!({"sku": "L", "prices": {"jp": yen("3400")}}),
    ];
    let (answers, end) = shop.load(&file).await;
    assert_eq!(results(&answers), ["added", "added", "added"]);
    assert_eq!(end["added"], 3);
    assert_eq!(
        (&answers[0]["key"], &answers[0]["id"]),
        (&json!("S"), &json!(ids[0]))
    );
    let all = [
        "S 1 19.90 EUR",
        "S 2 3200 JPY",
        "M 2 3300 JPY",
        "L 1 9.00 EUR",
        "L 2 3400 JPY",
    ];
    assert_eq!(shop.prices(&product).await, all);
    // One entry for each variant and line.
    assert_eq!(shop.changes().await.len(), 4);

    // Again.
    let version = "SELECT last_value FROM pricing.price_version";
    let before = shop.number(version).await;
    let (answers, _) = shop.load(&file).await;
    assert_eq!(results(&answers), ["unchanged"; 3]);
    assert_eq!(answers[0]["id"], json!(ids[0]));
    assert_eq!(shop.changes().await.len(), 4);
    assert_eq!(shop.number(version).await, before);

    let file = [
        json!({"sku": "S", "prices": {"eu": euro("18"), "jp": yen("3200")}}),
        json!({"sku": "M", "prices": {"jp": null, "eu": null}}),
        json!({"sku": "L", "prices": {}}),
    ];
    let (answers, _) = shop.load(&file).await;
    assert_eq!(results(&answers), ["changed", "changed", "unchanged"]);
    let all = [
        "S 1 18.00 EUR",
        "S 2 3200 JPY",
        "L 1 9.00 EUR",
        "L 2 3400 JPY",
    ];
    assert_eq!(shop.prices(&product).await, all);
    assert_eq!(shop.changes().await.len(), 6);
    // Removing it again is not a change.
    let (answers, _) = shop.load(&file[1..2]).await;
    assert_eq!(results(&answers), ["unchanged"]);
}

#[sqlx::test]
async fn a_file_puts_its_price_back(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S"]).await;
    let file = [json!({"sku": "S", "prices": {"eu": euro("19.90")}})];
    shop.load(&file).await;
    let (_, read) = shop.get(&format!("/products/{product}/base-prices")).await;
    let version = &read["variants"][0]["prices"][0]["version"];
    let staff = json!([{"variant": ids[0], "price": euro("5"), "version": version}]);
    assert_eq!(shop.set("1", staff).await.0, 200);
    let (answers, _) = shop.load(&file).await;
    assert_eq!(results(&answers), ["changed"]);
    assert_eq!(shop.prices(&product).await, ["S 1 19.90 EUR"]);
}

#[sqlx::test]
async fn a_wrong_line_does_not_stop_the_others(db: PgPool) {
    let shop = shop(&db).await;
    let (product, _) = shop.product(&["S", "M"]).await;
    let file = [
        json!({"sku": "GONE", "prices": {"eu": euro("1"), "mars": euro("1"), "jp": euro("1")}}),
        json!({"sku": "S", "prices": {"eu": euro("-1"), "jp": yen("5")}}),
        json!({"sku": "S", "prices": {"eu": {"amount": "1.x", "currency": "EUR"}}}),
        json!({"sku": "M", "prices": {"eu": euro("1000000000001")}}),
        json!({"prices": {}}),
        json!({"sku": "M ", "prices": {"eu": euro("2")}}),
    ];
    let (answers, end) = shop.load(&file).await;
    let named = |line: usize| {
        assert_eq!(answers[line]["result"], "refused");
        mistakes(&answers[line])
    };
    let expected = [
        mistake("sku", "unknown"),
        mistake("prices.jp", "wrong_currency"),
        mistake("prices.mars", "unknown"),
    ];
    assert_eq!(named(0), expected);
    assert_eq!(named(1), [mistake("prices.eu", "negative")]);
    assert_eq!(answers[2]["result"], "refused");
    assert_eq!(named(3), [mistake("prices.eu", "too_large")]);
    assert_eq!(named(4), [mistake("sku", "required")]);
    assert_eq!(answers[5]["result"], "added");
    assert_eq!((&end["added"], &end["refused"]), (&json!(1), &json!(5)));
    assert_eq!(shop.prices(&product).await, ["M 1 2.00 EUR"]);
}

#[sqlx::test]
async fn the_last_line_for_a_variant_counts(db: PgPool) {
    let shop = shop(&db).await;
    let (product, _) = shop.product(&["S"]).await;
    let line = |sku: &str, n: u32| json!({"sku": sku, "prices": {"eu": euro(&n.to_string())}});
    // The same text twice is a mistake in the file. Another way to write it is not.
    let (answers, _) = shop.load(&[line("S", 1), line("s", 2), line("S", 3)]).await;
    assert_eq!(results(&answers), ["added", "changed", "refused"]);
    assert_eq!(answers[2]["code"], "repeated_key");
    assert_eq!(shop.prices(&product).await, ["S 1 2.00 EUR"]);
}
