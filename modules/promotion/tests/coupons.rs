//! FR-001 to FR-005 and FR-008: coupon codes for staff and carts. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, euro, in_hours, mistakes, shop, short};

/// Each code of a cart with one piece, such as `EARLY` or `WELCOME unknown`.
async fn codes(shop: &Shop, variant: &str, codes: &str, more: &str) -> Vec<String> {
    let more = format!("&codes={codes}{more}");
    let answer = shop.try_cart(&[(variant, 1)], &more).await;
    let codes = answer["codes"].as_array().unwrap().iter();
    let short = codes.map(|one| {
        let code = one["code"].as_str().unwrap();
        one["reason"]
            .as_str()
            .map_or(code.to_owned(), |reason| format!("{code} {reason}"))
    });
    short.collect()
}

#[sqlx::test]
async fn a_promotion_only_with_its_code(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "100").await;
    let id = shop
        .add("Early", json!({"percent": "10", "needs_code": true}))
        .await;
    shop.add("Five", json!({"amount": euro("5")})).await;
    // Nobody can have a code yet, and the answer does not name it.
    assert_eq!(shop.cart(&[(&a, 1)]).await, ["Five 5.00 = 5.00"]);
    let (status, saved) = shop
        .coupons(&id, json!({"codes": [" early-10 "], "uses": 100}))
        .await;
    let expected = json!({"coupons": [{"id": "1", "code": "EARLY-10", "version": "1"}]});
    assert_eq!((status, saved), (200, expected));
    assert_eq!(shop.cart(&[(&a, 1)]).await, ["Five 5.00 = 5.00"]);

    let expected = json!({
        "lines": [{"variant": a, "quantity": 1, "total": euro("100.00"), "discount": euro("10.00")}],
        "total": euro("100.00"),
        "discount": euro("10.00"),
        "discounts": [{"promotion": "1", "name": "Early", "coupon": "1", "amount": euro("10.00"),
            "lines": [{"variant": a, "amount": euro("10.00")}]}],
        "others": [{"promotion": "2", "name": "Five", "reason": "another_is_better"}],
        "codes": [
            {"code": "EARLY-10", "coupon": "1", "promotion": "1", "reason": null},
            {"code": "WELCOME", "coupon": null, "promotion": null, "reason": "unknown"}
        ]
    });
    let answer = shop.try_cart(&[(&a, 1)], "&codes=Early-10,welcome").await;
    assert_eq!(answer, expected);
    // A promotion without a code has no coupon.
    let answer = shop.try_cart(&[(&a, 1)], "&codes=welcome").await;
    assert_eq!(answer["discounts"][0]["coupon"], Value::Null);
}

#[sqlx::test]
async fn why_a_code_does_not_count(db: PgPool) {
    let shop = shop(&db).await;
    let (own, a) = shop.priced("A", "100").await;
    let (_, b) = shop.priced("B", "100").await;
    let with_code = |more: Value| {
        let mut promotion = json!({"percent": "10", "needs_code": true, "combines": true});
        for (field, value) in more.as_object().unwrap() {
            promotion[field] = value.clone();
        }
        promotion
    };
    let one = shop.add("One", with_code(json!({"products": [own]}))).await;
    shop.coupons(&one, json!({"codes": ["ONE", "TWO", "OLD"]}))
        .await;
    let stop = json!({"version": "1", "stopped": true});
    assert_eq!(shop.edit_coupon("1", &stop).await.0, 200);
    let later = with_code(json!({"starts_at": in_hours(2)}));
    let later = shop.add("Later", later).await;
    shop.coupons(&later, json!({"codes": ["LATER"]})).await;
    let draft = shop
        .add("Draft", with_code(json!({"starts_at": null})))
        .await;
    shop.coupons(&draft, json!({"codes": ["DRAFT"]})).await;
    let japan = json!({"market": "2", "name": "Japan", "percent": "5", "starts_at": in_hours(-1),
        "needs_code": true});
    let (_, japan) = shop.post(&japan).await;
    let japan = japan["id"].as_str().unwrap();
    // The same code in another market is another one.
    let (status, _) = shop
        .coupons(japan, json!({"codes": ["JAPAN", "ONE"]}))
        .await;
    assert_eq!(status, 200);

    let all = "ONE,TWO,OLD,LATER,DRAFT,JAPAN";
    assert_eq!(
        codes(&shop, &a, all, "").await,
        [
            "ONE",
            "TWO same_promotion",
            "OLD stopped",
            "LATER not_running",
            "DRAFT not_running",
            "JAPAN unknown"
        ]
    );
    // The first good code counts, and not only the first one.
    assert_eq!(
        codes(&shop, &a, "OLD,TWO", "").await,
        ["OLD stopped", "TWO"]
    );
    assert_eq!(codes(&shop, &b, "ONE", "").await, ["ONE no_products"]);
    let soon = format!("&at={}", in_hours(3));
    assert_eq!(codes(&shop, &a, "LATER,ONE", &soon).await, ["LATER", "ONE"]);
    // Both count together, and each once.
    let more = format!("&codes=ONE,TWO,LATER{soon}");
    let answer = shop.try_cart(&[(&a, 1)], &more).await;
    let expected = ["One 10.00 = 10.00", "Later 9.00 = 9.00"];
    assert_eq!(short(&answer), expected);
    shop.add("Half", json!({"percent": "50"})).await;
    assert_eq!(codes(&shop, &a, "ONE", "").await, ["ONE another_is_better"]);
}

#[sqlx::test]
async fn a_promotion_never_loses_its_code(db: PgPool) {
    let shop = shop(&db).await;
    let more = json!({"percent": "50", "needs_code": true});
    let id = shop.add("Secret", more).await;
    let mut edit = json!({"version": "1", "name": "New", "percent": "50"});
    assert_eq!(shop.put(&id, &edit).await.0, 200);
    let (_, saved) = shop.get(&format!("/promotions/{id}")).await;
    assert_eq!(saved["needs_code"], true);
    edit["version"] = json!("2");
    edit["needs_code"] = json!(false);
    let (_, answer) = shop.put(&id, &edit).await;
    assert_eq!(mistakes(&answer), ["needs_code unknown_field"]);

    let all = shop.add("All", json!({"percent": "5"})).await;
    let (status, answer) = shop.coupons(&all, json!({"codes": ["ALL"]})).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["id needs_no_code".to_owned()])
    );
}

#[sqlx::test]
async fn codes_are_added_and_changed(db: PgPool) {
    let shop = shop(&db).await;
    let promotion = json!({"percent": "10", "needs_code": true});
    let id = shop.add("Early", promotion.clone()).await;
    let other = shop.add("Other", promotion).await;
    shop.coupons(&other, json!({"codes": ["TAKEN"]})).await;
    let many = |count: u32| -> Vec<_> { (1..=count).map(|n| format!("CODE-{n}")).collect() };
    let long = "A".repeat(51);
    for (request, expected) in [
        (json!({"codes": []}), vec!["codes required"]),
        (json!({"codes": many(1001)}), vec!["codes too_many"]),
        (
            json!({"codes": ["AB", long, "A B C", "É100", "A,B,C", "", "GOOD"]}),
            vec![
                "codes[0] invalid",
                "codes[1] invalid",
                "codes[2] invalid",
                "codes[3] invalid",
                "codes[4] invalid",
                "codes[5] invalid",
            ],
        ),
        (
            json!({"codes": ["GOOD", "taken", "good"]}),
            vec!["codes[2] repeated"],
        ),
        (json!({"codes": ["GOOD", "taken"]}), vec!["codes[1] taken"]),
        (json!({"codes": ["GOOD"], "uses": 0}), vec!["uses invalid"]),
        (
            json!({"codes": ["GOOD"], "uses": 1_000_000_001}),
            vec!["uses invalid"],
        ),
    ] {
        let (status, answer) = shop.coupons(&id, request.clone()).await;
        assert_eq!(status, 422, "{request}: {answer}");
        assert_eq!(mistakes(&answer), expected, "{request}");
    }
    let (_, answer) = shop.coupons(&id, json!({"codes": vec!["?"; 1000]})).await;
    assert_eq!(mistakes(&answer).len(), 20);
    // Nothing of a wrong request was saved.
    let count = "SELECT count(*) FROM promotion.coupon";
    assert_eq!(shop.number(count).await, 1);
    assert_eq!(shop.coupons("99", json!({"codes": ["GOOD"]})).await.0, 404);

    let codes = json!({"codes": ["ABC", "a_1".to_owned(), "A".repeat(50)], "uses": 1_000_000_000});
    let (status, saved) = shop.coupons(&id, codes).await;
    assert_eq!(status, 200, "{saved}");
    let first = saved["coupons"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(saved["coupons"][1]["code"], "A_1");
    let (status, saved) = shop.coupons(&id, json!({"codes": many(1000)})).await;
    assert_eq!(status, 200);
    assert_eq!(saved["coupons"][999]["code"], "CODE-1000");

    // The codes of one request are sorted.
    let list = format!("/promotions/{id}/coupons?limit=2");
    let (_, page) = shop.get(&list).await;
    let expected = json!({"id": first, "version": "1", "code": "ABC", "uses": 1_000_000_000,
        "used": 0, "stopped": false});
    assert_eq!(page["items"][1], expected);
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop.get(&format!("{list}&after={next}")).await;
    assert_eq!(page["items"][0]["code"], "A_1");
    assert_eq!(shop.get("/promotions/99/coupons").await.0, 404);

    // Missing uses take the limit away.
    let edit = json!({"version": "1", "stopped": true});
    let answer = shop.edit_coupon(&first, &edit).await;
    assert_eq!(answer, (200, json!({"id": first, "version": "2"})));
    let (_, page) = shop.get(&list).await;
    let expected = json!({"id": first, "version": "2", "code": "ABC", "uses": null,
        "used": 0, "stopped": true});
    assert_eq!(page["items"][1], expected);
    assert_eq!(shop.edit_coupon(&first, &edit).await.0, 409);
    let same = json!({"version": "2", "stopped": true});
    let answer = shop.edit_coupon(&first, &same).await;
    assert_eq!(answer, (200, json!({"id": first, "version": "2"})));
    let (_, answer) = shop
        .edit_coupon(&first, &json!({"version": "2", "uses": 0}))
        .await;
    assert_eq!(mistakes(&answer), ["uses invalid"]);
    assert_eq!(shop.edit_coupon("99999", &edit).await.0, 404);
    let log = format!(
        "SELECT count(*) FROM kernel.change WHERE kind = 'promotion.coupon' AND record_id = {first}"
    );
    assert_eq!(shop.number(&log).await, 2);
}

#[sqlx::test]
async fn wrong_codes_in_a_cart_and_permissions(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "100").await;
    let eleven: Vec<_> = (0..11).map(|n| format!("CODE{n}")).collect();
    for (codes, code) in [
        (eleven.join(","), "too_many"),
        ("ABC,abc".to_owned(), "repeated"),
        ("ABC,".to_owned(), "invalid"),
        (String::new(), "invalid"),
    ] {
        let address = format!("/markets/1/discounts?lines={a}:1&codes={codes}");
        let (status, answer) = shop.get(&address).await;
        assert_eq!(status, 422, "{codes}: {answer}");
        assert_eq!(mistakes(&answer), [format!("codes {code}")], "{codes}");
    }
    assert_eq!(
        codes(&shop, &a, &eleven[..10].join(","), "").await.len(),
        10
    );

    let id = shop
        .add("Early", json!({"percent": "10", "needs_code": true}))
        .await;
    shop.coupons(&id, json!({"codes": ["EARLY"]})).await;
    let list = format!("/promotions/{id}/coupons");
    let edit = json!({"version": "1", "uses": 5});
    let add = json!({"codes": ["MORE"]});
    for (permission, reads, changes) in [("promotion.view", 200, 403), ("promotion.edit", 403, 200)]
    {
        let key = shop.app(&[permission]).await;
        assert_eq!(shop.send(&key, "GET", &list, None).await.0, reads);
        assert_eq!(shop.send(&key, "POST", &list, Some(&add)).await.0, changes);
        let edit = shop.send(&key, "PUT", "/coupons/1", Some(&edit));
        assert_eq!(edit.await.0, changes);
    }
}
