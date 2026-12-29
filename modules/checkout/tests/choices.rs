//! What a buyer chooses, from the spec `043-cart-totals`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, mistakes, shop};

const HERE: &str = "checkout/channels/eu_web";

/// The country, postcode, method and codes that the answer has.
fn choices(answer: &Value) -> Value {
    let codes: Vec<_> = answer["codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|code| &code["code"])
        .collect();
    json!([answer["address"], answer["shipping_method"], codes])
}

#[sqlx::test]
async fn each_choice_is_changed_alone(db: PgPool) {
    let shop = shop(&db).await;
    let (same, changed) = (
        (200, json!({"changed": false})),
        (200, json!({"changed": true})),
    );
    let paris = json!({"country": "FR", "postcode": " 75001 "});
    assert_eq!(shop.put(ANNA, "address", paris.clone()).await, changed);
    assert_eq!(shop.put(ANNA, "address", paris).await, same);
    let method = json!({"method": "standard"});
    assert_eq!(
        shop.put(ANNA, "shipping_method", method.clone()).await,
        changed
    );
    assert_eq!(shop.put(ANNA, "shipping_method", method).await, same);
    assert_eq!(
        shop.put(ANNA, "codes", json!({"codes": ["aaa", "bbb"]}))
            .await,
        changed
    );
    assert_eq!(
        shop.put(ANNA, "codes", json!({"codes": ["AAA", " bbb"]}))
            .await,
        same
    );
    let expected = json!([{"country": "FR", "postcode": "75001"}, "standard", ["AAA", "BBB"]]);
    assert_eq!(choices(&shop.read(ANNA).await), expected);
    // An empty postcode is none.
    assert_eq!(
        shop.put(ANNA, "address", json!({"country": "BE", "postcode": " "}))
            .await,
        changed
    );
    assert_eq!(shop.put(ANNA, "shipping_method", json!({})).await, changed);
    let expected = json!([{"country": "BE", "postcode": null}, null, ["AAA", "BBB"]]);
    assert_eq!(choices(&shop.read(ANNA).await), expected);

    let expected = ["1 changed"; 5];
    assert_eq!(shop.log().await, expected);
    assert_eq!(shop.send(ANNA, "DELETE", HERE, Value::Null).await, changed);
    assert_eq!(shop.send(ANNA, "DELETE", HERE, Value::Null).await, same);
    assert_eq!(choices(&shop.read(ANNA).await), json!([null, null, []]));
    assert_eq!(shop.log().await.last().unwrap(), "1 deleted");
    // To choose nothing is no change.
    assert_eq!(shop.put(ANNA, "codes", json!({"codes": []})).await, same);
    assert_eq!(shop.number("SELECT count(*) FROM checkout.choice").await, 0);
}

#[sqlx::test]
async fn nobody_sees_the_choices_of_another_one(db: PgPool) {
    let shop = shop(&db).await;
    let key = format!("Bearer {}", shop.app("App").await);
    let everybody = [
        ("Visitor", ANNA),
        ("Visitor", BEN),
        ("Authorization", key.as_str()),
    ];
    let address = format!("{HERE}/codes");
    for (number, who) in everybody.into_iter().enumerate() {
        let codes = json!({"codes": [format!("CODE{number}")]});
        assert_eq!(
            shop.request(Some(who), "PUT", &address, None, &codes)
                .await
                .0,
            200
        );
    }
    for (number, who) in everybody.into_iter().enumerate() {
        let (_, own) = shop
            .request(Some(who), "GET", HERE, None, &Value::Null)
            .await;
        assert_eq!(
            choices(&own),
            json!([null, null, [format!("CODE{number}")]])
        );
        let (_, other) = shop
            .request(
                Some(who),
                "GET",
                "checkout/channels/jp_web",
                None,
                &Value::Null,
            )
            .await;
        assert_eq!(choices(&other), json!([null, null, []]));
    }
    shop.send(BEN, "DELETE", HERE, Value::Null).await;
    // The other channel is not touched either.
    shop.send(ANNA, "DELETE", "checkout/channels/jp_web", Value::Null)
        .await;
    assert_eq!(
        choices(&shop.read(ANNA).await),
        json!([null, null, ["CODE0"]])
    );
    assert_eq!(choices(&shop.read(BEN).await), json!([null, null, []]));
    // Without the header, there is nothing to find again.
    let (status, nobody) = shop.request(None, "GET", HERE, None, &Value::Null).await;
    assert_eq!((status, choices(&nobody)), (200, json!([null, null, []])));
    let codes = json!({"codes": ["AAA"]});
    assert_eq!(
        shop.request(None, "PUT", &address, None, &codes).await.0,
        400
    );
    // The secret text of a guest is not saved.
    let secret = "SELECT count(*) FROM checkout.choice WHERE owner LIKE '%aaaaaaaa%'";
    assert_eq!(shop.number(secret).await, 0);
}

#[sqlx::test]
async fn wrong_choices_change_nothing(db: PgPool) {
    let shop = shop(&db).await;
    let many: Vec<_> = (0..11).map(|n| format!("CODE{n}")).collect();
    for (what, body, expected) in [
        ("address", json!({"country": "JP"}), "country unknown"),
        ("address", json!({"country": "fr"}), "country unknown"),
        (
            "address",
            json!({"country": "FR", "postcode": "1234567890123"}),
            "postcode invalid",
        ),
        (
            "address",
            json!({"country": "FR", "postcode": "75001!"}),
            "postcode invalid",
        ),
        (
            "shipping_method",
            json!({"method": "By plane"}),
            "method invalid",
        ),
        ("shipping_method", json!({"method": ""}), "method invalid"),
        ("codes", json!({"codes": many}), "codes too_many"),
        ("codes", json!({"codes": ["AAA", "aaa"]}), "codes repeated"),
        ("codes", json!({"codes": ["AAA", " "]}), "codes invalid"),
        (
            "codes",
            json!({"codes": ["AAA", "10%"]}),
            "codes[1] invalid",
        ),
        (
            "codes",
            json!({"codes": ["A".repeat(51)]}),
            "codes[0] invalid",
        ),
    ] {
        let (status, answer) = shop.put(ANNA, what, body.clone()).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{body}"
        );
    }
    assert!(shop.log().await.is_empty());
    assert_eq!(
        shop.put(ANNA, "codes", json!({"codes": many[1..]})).await.0,
        200
    );
    // A closed channel and one that does not exist.
    sqlx::raw_sql("UPDATE catalog.channel SET open = false WHERE id = 1")
        .execute(&db)
        .await
        .unwrap();
    for channel in ["eu_web", "9"] {
        let here = format!("checkout/channels/{channel}");
        assert_eq!(shop.send(ANNA, "GET", &here, Value::Null).await.0, 404);
        assert_eq!(shop.send(ANNA, "DELETE", &here, Value::Null).await.0, 404);
        for (what, body) in [
            ("address", json!({"country": "FR"})),
            ("shipping_method", json!({"method": "standard"})),
            ("codes", json!({"codes": ["AAA"]})),
        ] {
            assert_eq!(
                shop.send(ANNA, "PUT", &format!("{here}/{what}"), body)
                    .await
                    .0,
                404
            );
        }
    }
    // The choices are there again when it opens.
    sqlx::raw_sql("UPDATE catalog.channel SET open = true WHERE id = 1")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(shop.read(ANNA).await["codes"].as_array().unwrap().len(), 10);
}

#[sqlx::test]
async fn old_choices_go_away(db: PgPool) {
    let shop = shop(&db).await;
    let code = || json!({"codes": ["AAA"]});
    for guest in 0..25 {
        shop.choose(&format!("{guest:064}"), "codes", code()).await;
    }
    let old = "UPDATE checkout.choice SET changed_at = now() - interval '91 days' WHERE id <= 12;
         UPDATE checkout.choice SET changed_at = now() - interval '89 days' WHERE id > 12";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    // Whoever chooses something again keeps the rest too.
    shop.choose(
        &format!("{:064}", 0),
        "shipping_method",
        json!({"method": "standard"}),
    )
    .await;
    let count = async || shop.number("SELECT count(*) FROM checkout.choice").await;
    assert_eq!(count().await, 25);
    // A new one takes at most 10 old ones away.
    for expected in [16, 16] {
        let guest = format!("{:0>64}", 100 + count().await);
        shop.choose(&guest, "codes", code()).await;
        assert_eq!(count().await, expected);
    }
    let deleted = shop
        .log()
        .await
        .iter()
        .filter(|one| one.ends_with("deleted"))
        .count();
    assert_eq!(deleted, 11);
}

#[sqlx::test]
async fn another_module_gets_the_same_answer(db: PgPool) {
    use catalog::api::ChannelCode;
    use checkout::api::{ForgetChoices, SetAddress, SetCodes, SetShippingMethod, totals};
    let shop = shop(&db).await;
    shop.ready(true).await;
    let mug = shop.sold("MUG", "100", Value::Null).await;
    shop.promotion("Early", "10", &["EARLY"], None).await;
    let (anna, ben) = (Caller::visitor("anna"), Caller::visitor("ben"));
    let line = cart::api::AddLine {
        channel: ChannelCode::new("eu_web"),
        variant: mug.parse().unwrap(),
        quantity: 1,
    };
    shop.database.execute(&anna, &line).await.unwrap();
    let address = SetAddress {
        channel: ChannelCode::new("eu_web"),
        country: "FR".to_owned(),
        postcode: None,
    };
    shop.database.execute(&anna, &address).await.unwrap();
    let method = SetShippingMethod {
        channel: ChannelCode::new("eu_web"),
        method: Some("standard".to_owned()),
    };
    shop.database.execute(&anna, &method).await.unwrap();
    let codes = SetCodes {
        channel: ChannelCode::new("eu_web"),
        codes: vec!["early".to_owned()],
    };
    shop.database.execute(&anna, &codes).await.unwrap();
    let own = totals(&shop.database, &anna, &ChannelCode::new("eu_web"))
        .await
        .unwrap();
    assert!(own.missing.is_empty());
    assert_eq!(own.total.unwrap().minor(), 9500);
    assert_eq!(
        totals(&shop.database, &ben, &ChannelCode::new("eu_web"))
            .await
            .unwrap()
            .goods
            .minor(),
        0
    );
    let nowhere = totals(&shop.database, &anna, &ChannelCode::new("9")).await;
    assert!(matches!(nowhere, Err(CommandError::NotFound(_))));
    shop.database
        .execute(
            &anna,
            &ForgetChoices {
                channel: ChannelCode::new("eu_web"),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        totals(&shop.database, &anna, &ChannelCode::new("eu_web"))
            .await
            .unwrap()
            .total,
        None
    );
}
