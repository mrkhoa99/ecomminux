//! Which methods an address gets, from the spec `041-shipping-rates`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, mistakes, shop};

#[sqlx::test]
async fn the_weight_decides_the_price(db: PgPool) {
    let shop = shop(&db).await;
    let (gram, half) = (
        shop.variant("GRAM", "0.01").await,
        shop.variant("HALF", "0.01").await,
    );
    shop.weigh(&gram, 1).await;
    shop.weigh(&half, 500).await;
    let rates =
        json!([{"up_to": 1000, "price": euro("4.90")}, {"up_to": 10000, "price": euro("7.90")}]);
    shop.add("standard", json!({"rates": rates})).await;
    let rates = json!([{"up_to": 1000, "price": euro("9")}, {"price": euro("12")}]);
    shop.add("express", json!({"rates": rates})).await;
    for (halves, grams, expected) in [
        (1, 1, ["standard 4.90", "express 9.00"]),
        (1, 500, ["standard 4.90", "express 9.00"]),
        (1, 501, ["standard 7.90", "express 12.00"]),
        (19, 500, ["standard 7.90", "express 12.00"]),
        (19, 501, ["express 12.00", "standard: too_heavy"]),
        (
            2_000_000_000,
            2_000_000_000,
            ["express 12.00", "standard: too_heavy"],
        ),
    ] {
        let lines = [(half.as_str(), halves), (gram.as_str(), grams)];
        assert_eq!(
            shop.rates(&lines, "country=FR").await,
            expected,
            "{halves} {grams}"
        );
    }
    let (_, answer) = shop.try_it(&[(&half, 2), (&gram, 3)], "country=FR").await;
    let expected = json!({"needed": true, "grams": 1003, "others": [],
        "methods": [{"code": "standard", "name": "standard", "price": euro("7.90")},
            {"code": "express", "name": "express", "price": euro("12.00")}]});
    assert_eq!(answer, expected);
}

#[sqlx::test]
async fn a_method_is_free_from_a_value_on(db: PgPool) {
    let shop = shop(&db).await;
    let cent = shop.variant("CENT", "0.01").await;
    let gift = shop.other("GIFT", "virtual", "100").await;
    shop.add("a", json!({"free_from": euro("50")})).await;
    shop.add("b", json!({"rates": [{"price": euro("3")}]}))
        .await;
    for (cents, expected) in [
        (4999, ["b 3.00", "a 5.00"]),
        (5000, ["a 0.00", "b 3.00"]),
        (6000, ["a 0.00", "b 3.00"]),
    ] {
        assert_eq!(shop.rates(&[(&cent, cents)], "country=FR").await, expected);
    }
    // Only what is sent counts.
    let lines = [(gift.as_str(), 1), (cent.as_str(), 1)];
    assert_eq!(shop.rates(&lines, "country=FR").await, ["b 3.00", "a 5.00"]);
    // A method that is too light is not offered, also if it would be free.
    shop.weigh(&cent, 1).await;
    let rates = json!([{"up_to": 10, "price": euro("1")}]);
    shop.add("c", json!({"free_from": euro("1"), "rates": rates}))
        .await;
    let expected = ["b 3.00", "a 5.00", "c: too_heavy"];
    assert_eq!(shop.rates(&[(&cent, 100)], "country=FR").await, expected);
}

#[sqlx::test]
async fn the_place_decides_the_methods(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.variant("MUG", "10").await;
    shop.add("belgium", json!({"countries": ["BE"]})).await;
    shop.add("both", json!({"countries": ["BE", "FR"]})).await;
    shop.add(
        "islands",
        json!({"countries": ["FR"], "only_postcodes": ["20", "97"]}),
    )
    .await;
    shop.add(
        "mainland",
        json!({"countries": ["FR"], "not_postcodes": ["20", "97"]}),
    )
    .await;
    shop.add("off", json!({"active": false})).await;
    let but = json!({"only_postcodes": ["2"], "not_postcodes": ["201"]});
    shop.add("some", but).await;
    for (address, expected) in [
        (
            "country=BE&postcode=1000",
            vec![
                "belgium 5.00",
                "both 5.00",
                "islands: country",
                "mainland: country",
                "some: postcode",
            ],
        ),
        (
            "country=FR&postcode=75001",
            vec![
                "both 5.00",
                "mainland 5.00",
                "belgium: country",
                "islands: postcode",
                "some: postcode",
            ],
        ),
        (
            "country=FR&postcode=20-000",
            vec![
                "both 5.00",
                "islands 5.00",
                "some 5.00",
                "belgium: country",
                "mainland: postcode",
            ],
        ),
        (
            "country=FR&postcode=20100",
            vec![
                "both 5.00",
                "islands 5.00",
                "belgium: country",
                "mainland: postcode",
                "some: postcode",
            ],
        ),
        (
            "country=FR",
            vec![
                "both 5.00",
                "belgium: country",
                "islands: postcode_missing",
                "mainland: postcode_missing",
                "some: postcode_missing",
            ],
        ),
        (
            "country=FR&postcode=",
            vec![
                "both 5.00",
                "belgium: country",
                "islands: postcode_missing",
                "mainland: postcode_missing",
                "some: postcode_missing",
            ],
        ),
        // Shorter than the rule.
        (
            "country=FR&postcode=9",
            vec![
                "both 5.00",
                "mainland 5.00",
                "belgium: country",
                "islands: postcode",
                "some: postcode",
            ],
        ),
    ] {
        assert_eq!(
            shop.rates(&[(&mug, 1)], address).await,
            expected,
            "{address}"
        );
    }
    // It was added last, but methods with the same price are sorted by code.
    shop.add("airport", json!({"only_postcodes": ["sw1 a"]}))
        .await;
    let address = "country=BE&postcode=Sw1a%201aa";
    let expected = [
        "airport 5.00",
        "belgium 5.00",
        "both 5.00",
        "islands: country",
        "mainland: country",
        "some: postcode",
    ];
    assert_eq!(shop.rates(&[(&mug, 1)], address).await, expected);
    // Nothing of another market.
    let yen = json!({"amount": "500", "currency": "JPY"});
    shop.add("japan", json!({"market": "2", "rates": [{"price": yen}]}))
        .await;
    let rates = shop.rates(&[(&mug, 1)], "country=BE").await;
    assert!(
        !rates.iter().any(|rate| rate.starts_with("japan")),
        "{rates:?}"
    );
}

#[sqlx::test]
async fn a_missing_weight_is_not_zero(db: PgPool) {
    let shop = shop(&db).await;
    let (mug, sofa) = (
        shop.variant("MUG", "10").await,
        shop.variant("SOFA", "900").await,
    );
    let gift = shop.other("GIFT", "virtual", "50").await;
    shop.weigh(&mug, 300).await;
    shop.add("any", json!({})).await;
    let rates = json!([{"up_to": 1000, "price": euro("1")}, {"price": euro("90")}]);
    shop.add("by_weight", json!({"rates": rates})).await;
    let address = "country=FR";
    assert_eq!(
        shop.rates(&[(&mug, 1)], address).await,
        ["by_weight 1.00", "any 5.00"]
    );
    let lines = [(mug.as_str(), 1), (sofa.as_str(), 1)];
    assert_eq!(
        shop.rates(&lines, address).await,
        ["any 5.00", "by_weight: weight_missing"]
    );
    let (_, answer) = shop.try_it(&lines, address).await;
    assert_eq!(
        (&answer["needed"], &answer["grams"]),
        (&json!(true), &Value::Null)
    );
    // Something that is not sent needs no weight.
    let lines = [(mug.as_str(), 1), (gift.as_str(), 1)];
    assert_eq!(
        shop.rates(&lines, address).await,
        ["by_weight 1.00", "any 5.00"]
    );
    let (status, answer) = shop.try_it(&[(&gift, 3)], address).await;
    let nothing = json!({"needed": false, "grams": 0, "methods": [], "others": []});
    assert_eq!((status, answer), (200, nothing));
}

#[sqlx::test]
async fn a_wrong_question_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.variant("MUG", "1000000000").await;
    let unpriced = shop.variant("CUP", "").await;
    shop.add("a", json!({"free_from": euro("1")})).await;
    let many: Vec<_> = (1..=101).map(|n| format!("{n}:1")).collect();
    let many = many.join(",");
    for (question, expected) in [
        ("country=FR".to_owned(), "lines required"),
        (format!("lines={mug}&country=FR"), "lines invalid"),
        (format!("lines={mug}:0&country=FR"), "lines invalid"),
        (
            format!("lines={mug}:1,{mug}:1&country=FR"),
            "lines repeated",
        ),
        (format!("lines={many}&country=FR"), "lines too_many"),
        ("lines=999:1&country=FR".to_owned(), "lines unknown"),
        (
            format!("lines={mug}:4000000000&country=FR"),
            "lines too_large",
        ),
        (format!("lines={mug}:1"), "country unknown"),
        (format!("lines={mug}:1&country=JP"), "country unknown"),
        (
            format!("lines={mug}:1&country=FR&postcode=1234567890123"),
            "postcode invalid",
        ),
        (
            format!("lines={mug}:1&country=FR&postcode=7%2F5"),
            "postcode invalid",
        ),
    ] {
        let (status, answer) = shop.get(&format!("/markets/1/rates?{question}")).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{question}"
        );
    }
    let (status, _) = shop
        .get(&format!("/markets/9/rates?lines={mug}:1&country=FR"))
        .await;
    assert_eq!(status, 404);
    // Without a price, it cannot be bought, so it makes nothing free.
    assert_eq!(
        shop.rates(&[(&unpriced, 9)], "country=FR").await,
        ["a 5.00"]
    );
}
