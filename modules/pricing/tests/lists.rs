//! Price lists: quantities and periods. Written from the spec, before the code. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, SystemTime};

use pricing::api::current_prices;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, in_hours, mistake, mistakes, shop, yen};

// Story 1

#[sqlx::test]
async fn a_larger_quantity_is_cheaper(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG", "CUP"]).await;
    let mug = &ids[0];
    shop.base(mug, euro("9")).await;
    let list = shop.list(Some(&in_hours(-1)), None).await;
    let prices = json!({"prices": [
        {"variant": mug, "quantity": 100, "price": euro("6.50")},
        {"variant": mug, "quantity": 10, "price": euro("8")},
    ]});
    let address = format!("/price-lists/{list}/prices");
    let (status, saved) = shop.change("PUT", &address, prices).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["prices"][0]["quantity"], 100);
    let expected = [
        ("", "9.00"),
        ("quantity=9", "9.00"),
        ("quantity=10", "8.00 list 1"),
        ("quantity=99", "8.00 list 1"),
        ("quantity=100", "6.50 list 1"),
        ("quantity=4000000", "6.50 list 1"),
    ];
    for (quantity, price) in expected {
        assert_eq!(shop.price(mug, quantity).await, price, "{quantity}");
    }
    assert_eq!(shop.price(&ids[1], "quantity=100").await, "none");

    // A list never makes it dearer.
    shop.in_list(&list, mug, 1, euro("9.01")).await;
    assert_eq!(shop.price(mug, "").await, "9.00");
    shop.in_list(&list, mug, 1, euro("9")).await;
    assert_eq!(shop.price(mug, "").await, "9.00");
    // Only a price of a list is enough.
    shop.in_list(&list, &ids[1], 5, euro("3")).await;
    assert_eq!(shop.price(&ids[1], "quantity=4").await, "none");
    assert_eq!(shop.price(&ids[1], "quantity=5").await, "3.00 list 1");
    // Another market has its own.
    let (_, japan) = shop.get(&format!("/markets/2/variants/{mug}/price")).await;
    assert_eq!(
        japan,
        json!({"price": null, "total": null, "list": null, "former": null, "reasons": []})
    );
}

#[sqlx::test]
async fn every_mistake_in_a_list_is_named(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B", "C", "D"]).await;
    let list = shop.list(None, None).await;
    let address = format!("/price-lists/{list}/prices");
    let wrong = json!({"prices": [
        {"variant": ids[0], "price": yen("5")},
        {"variant": ids[1], "price": euro("-1")},
        {"variant": ids[1], "price": euro("1"), "quantity": 0},
        {"variant": ids[2], "price": euro("1000000000001"), "quantity": 1_000_001},
        {"variant": "999", "price": euro("5")},
        {"variant": ids[3], "price": euro("5")},
        {"variant": ids[3], "price": euro("6"), "quantity": 1},
        {"variant": ids[3], "price": euro("4"), "quantity": 2},
    ]});
    let (status, answer) = shop.change("PUT", &address, wrong).await;
    let expected = [
        mistake("prices[0].price", "wrong_currency"),
        mistake("prices[1].price", "negative"),
        mistake("prices[2].quantity", "invalid"),
        mistake("prices[3].quantity", "invalid"),
        mistake("prices[3].price", "too_large"),
        mistake("prices[4].variant", "unknown"),
        mistake("prices[6].variant", "repeated"),
    ];
    assert_eq!((status, mistakes(&answer)), (422, expected.to_vec()));
    let many: Vec<_> = (0..1001)
        .map(|n| json!({"variant": ids[0], "quantity": n + 1, "price": euro("5")}))
        .collect();
    for wrong in [json!([]), json!(many)] {
        let (_, answer) = shop.change("PUT", &address, json!({"prices": wrong})).await;
        assert_eq!(mistakes(&answer), [mistake("prices", "invalid")]);
    }
    let one = json!({"prices": [{"variant": ids[0], "price": euro("5")}]});
    let (status, _) = shop.change("PUT", "/price-lists/9/prices", one).await;
    assert_eq!(status, 404);
    assert_eq!(
        shop.number("SELECT count(*) FROM pricing.list_price").await,
        0
    );

    let (day, next) = (in_hours(24), in_hours(48));
    for (list, expected) in [
        (
            json!({"market": "9", "name": " "}),
            vec![mistake("market", "unknown"), mistake("name", "required")],
        ),
        (
            json!({"market": "1", "name": "x".repeat(101)}),
            vec![mistake("name", "too_long")],
        ),
        (
            json!({"market": "1", "name": "a\nb"}),
            vec![mistake("name", "invalid")],
        ),
        (
            json!({"market": "1", "name": "a", "starts_at": next, "ends_at": day}),
            vec![mistake("ends_at", "invalid")],
        ),
        (
            json!({"market": "1", "name": "a", "starts_at": day, "ends_at": day}),
            vec![mistake("ends_at", "invalid")],
        ),
        (
            json!({"market": "1", "name": "a", "starts_at": "9000-01-01T00:00:00Z"}),
            vec![mistake("starts_at", "invalid")],
        ),
        (
            json!({"market": "1", "name": "a", "ends_at": "9000-01-01T00:00:00Z"}),
            vec![mistake("ends_at", "invalid")],
        ),
    ] {
        let (status, answer) = shop.change("POST", "/price-lists", list).await;
        assert_eq!((status, mistakes(&answer)), (422, expected));
    }
}

#[sqlx::test]
async fn nobody_overwrites_a_list_that_they_have_not_seen(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B"]).await;
    let list = shop.list(Some(&in_hours(-1)), None).await;
    let address = format!("/price-lists/{list}/prices");
    let set = async |prices: Value| {
        shop.change("PUT", &address, json!({"prices": prices}))
            .await
    };
    let one = |price: Value| json!({"variant": ids[0], "quantity": 5, "price": price});
    let (_, first) = set(json!([one(euro("5"))])).await;
    let version = first["prices"][0]["version"].clone();
    let count = shop.changes().await.len();
    // The second price must not be saved either.
    let other = json!({"variant": ids[1], "price": euro("1")});
    assert_eq!(set(json!([other, one(euro("4"))])).await.0, 409);
    let mut same = one(euro("5.0"));
    same["version"] = version.clone();
    let (status, answer) = set(json!([same])).await;
    assert_eq!((status, &answer["prices"][0]["version"]), (200, &version));
    assert_eq!(shop.changes().await.len(), count);
    let mut gone = one(Value::Null);
    assert_eq!(set(json!([gone])).await.0, 409);
    gone["version"] = version.clone();
    let (status, answer) = set(json!([gone])).await;
    assert_eq!(
        (status, &answer["prices"][0]["version"]),
        (200, &Value::Null)
    );
    assert_eq!(shop.price(&ids[0], "quantity=5").await, "none");
    assert_eq!(shop.changes().await.len(), count + 1);

    let edit = |version: &str| json!({"version": version, "name": " Weekend "});
    let own = format!("/price-lists/{list}");
    assert_eq!(shop.change("PUT", &own, edit("2")).await.0, 409);
    let (status, saved) = shop.change("PUT", &own, edit("1")).await;
    assert_eq!((status, saved), (200, json!({"id": list, "version": "2"})));
    // The same again is not a change.
    let (_, saved) = shop.change("PUT", &own, edit("2")).await;
    assert_eq!(saved["version"], "2");
    assert_eq!(shop.change("PUT", "/price-lists/9", edit("1")).await.0, 404);
    let sql = "SELECT action FROM kernel.change WHERE kind = 'pricing.price_list' ORDER BY id";
    let actions = [
        "created",
        "prices_changed",
        "prices_changed",
        "edited",
        "period_changed",
    ];
    assert_eq!(shop.texts(sql).await, actions);
    let sql = "SELECT DISTINCT action FROM kernel.change WHERE kind = 'pricing.variant'";
    assert_eq!(shop.texts(sql).await, ["list_price_changed"]);
}

// Story 2

#[sqlx::test]
async fn a_sale_counts_from_its_start_until_its_end(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    let mug = &ids[0];
    shop.base(mug, euro("9")).await;
    let (starts, ends) = (in_hours(48), in_hours(120));
    let sale = shop.list(Some(&starts), Some(&ends)).await;
    shop.in_list(&sale, mug, 1, euro("7")).await;
    let id: i64 = mug.parse().unwrap();
    let time = |text: &str| -> SystemTime {
        let time: ecomminux_kernel::api::Time = serde_json::from_value(json!(text)).unwrap();
        time.0
    };
    let step = Duration::from_micros(1);
    for (at, list) in [
        (time(&starts) - step, None),
        (time(&starts), Some(1)),
        (time(&ends) - step, Some(1)),
        (time(&ends), None),
    ] {
        let price = current_prices(&shop.database, 1, None, &[(id, 1)], Some(at)).await;
        assert_eq!(price.unwrap()[0].as_ref().unwrap().list, list);
    }
    assert_eq!(shop.price(mug, "").await, "9.00");
    assert_eq!(
        shop.price(mug, &format!("at={}", in_hours(50))).await,
        "7.00 list 1 former 9.00"
    );
    let (status, answer) = shop
        .get(&format!(
            "/markets/1/variants/{mug}/price?at={}",
            in_hours(-1)
        ))
        .await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec![mistake("at", "past")])
    );

    shop.wait("3 days").await;
    assert_eq!(shop.price(mug, "").await, "7.00 list 1 former 9.00");
    shop.wait("3 days").await;
    assert_eq!(shop.price(mug, "").await, "9.00");
}

#[sqlx::test]
async fn staff_change_the_period(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    let mug = &ids[0];
    shop.base(mug, euro("9")).await;
    let draft = shop.list(None, Some(&in_hours(100))).await;
    shop.in_list(&draft, mug, 1, euro("7")).await;
    let later = format!("at={}", in_hours(20));
    assert_eq!(shop.price(mug, &later).await, "9.00");
    // A start in the past means now.
    let start = in_hours(-10);
    assert_eq!(shop.plan(&draft, Some(&start), None).await.0, 200);
    assert_eq!(shop.price(mug, "").await, "7.00 list 1 former 9.00");
    let cannot = |answer: (u16, Value)| {
        assert_eq!(
            (answer.0, mistakes(&answer.1)),
            (422, vec![mistake("starts_at", "running")])
        );
    };
    cannot(shop.plan(&draft, Some(&in_hours(-20)), None).await);
    cannot(shop.plan(&draft, Some(&in_hours(-1)), None).await);
    // Another end, and then one that is over.
    let end = in_hours(10);
    assert_eq!(shop.plan(&draft, Some(&start), Some(&end)).await.0, 200);
    assert_eq!(shop.price(mug, "").await, "7.00 list 1 former 9.00");
    assert_eq!(shop.price(mug, &later).await, "9.00");
    let end = in_hours(-2);
    assert_eq!(shop.plan(&draft, Some(&start), Some(&end)).await.0, 200);
    assert_eq!(shop.price(mug, "").await, "9.00");
    // It starts again later, and becomes a draft.
    let start = in_hours(5);
    assert_eq!(shop.plan(&draft, Some(&start), None).await.0, 200);
    assert_eq!(shop.price(mug, "").await, "9.00");
    assert!(shop.price(mug, &later).await.starts_with("7.00 list 1"));
    assert_eq!(shop.plan(&draft, None, None).await.0, 200);
    assert_eq!(shop.price(mug, &later).await, "9.00");
}

#[sqlx::test]
async fn the_lower_of_two_sales_counts(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    let mug = &ids[0];
    shop.base(mug, euro("9")).await;
    let start = in_hours(1);
    for price in ["7", "6", "8"] {
        let list = shop.list(Some(&start), None).await;
        shop.in_list(&list, mug, 1, euro(price)).await;
    }
    shop.wait("2 hours").await;
    assert_eq!(shop.price(mug, "").await, "6.00 list 2 former 9.00");
}

#[sqlx::test]
async fn lists_can_be_read(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B"]).await;
    let start = "2090-01-08T00:00:00Z";
    let sale = shop.list(Some(start), None).await;
    let japan = json!({"market": "2", "name": "Japan", "ends_at": "2090-01-08T00:00:00.5Z"});
    shop.change("POST", "/price-lists", japan).await;
    let first = json!({"id": "1", "version": "1", "market": "1", "group": null, "name": "List",
        "starts_at": start, "ends_at": null});
    let second = json!({"id": "2", "version": "1", "market": "2", "group": null, "name": "Japan",
        "starts_at": null, "ends_at": "2090-01-08T00:00:00.500000Z"});
    let (_, all) = shop.get("/price-lists").await;
    assert_eq!(all["items"], json!([first, second]));
    let (_, own) = shop.get("/price-lists?market=2").await;
    assert_eq!(own["items"], json!([second]));
    let (_, page) = shop.get("/price-lists?limit=1").await;
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop
        .get(&format!("/price-lists?limit=1&after={next}"))
        .await;
    assert_eq!(page, json!({"items": [second], "next": null}));

    for (variant, quantity) in [(1, 1), (0, 20), (0, 3), (1, 7)] {
        shop.in_list(&sale, &ids[variant], quantity, euro("5"))
            .await;
    }
    let mut found = Vec::new();
    let mut after = String::new();
    loop {
        let (_, page) = shop
            .get(&format!("/price-lists/{sale}/prices?limit=3{after}"))
            .await;
        for item in page["items"].as_array().unwrap() {
            assert_eq!(item["price"], euro("5.00"));
            assert!(item["version"].is_string());
            found.push((
                item["variant"].as_str().unwrap().to_owned(),
                item["quantity"].as_u64(),
            ));
        }
        let Some(next) = page["next"].as_str() else {
            break;
        };
        after = format!("&after={next}");
    }
    let (a, b) = (ids[0].clone(), ids[1].clone());
    assert_eq!(
        found,
        [
            (a.clone(), Some(3)),
            (a, Some(20)),
            (b.clone(), Some(1)),
            (b, Some(7))
        ]
    );
    assert_eq!(shop.get("/price-lists/9/prices").await.0, 404);
    assert_eq!(
        shop.get("/price-lists/2/prices").await.1["items"],
        json!([])
    );
    assert_eq!(shop.get("/markets/1/variants/999/price").await.0, 404);
    assert_eq!(
        shop.get(&format!("/markets/9/variants/{}/price", ids[0]))
            .await
            .0,
        404
    );
    let zero = format!("/markets/1/variants/{}/price?quantity=0", ids[0]);
    assert_eq!(
        mistakes(&shop.get(&zero).await.1),
        [mistake("quantity", "invalid")]
    );
}

/// FR-010.
#[sqlx::test]
async fn lists_need_the_same_permissions(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    let view = shop.app(&["pricing.view"]).await;
    let edit = shop.app(&["pricing.edit"]).await;
    let price = format!("/markets/1/variants/{}/price", ids[0]);
    let new = json!({"market": "1", "name": "A"});
    let change = json!({"version": "1", "name": "B"});
    let prices = json!({"prices": [{"variant": ids[0], "price": euro("5")}]});
    let requests = [
        ("POST", "/price-lists", new, &edit),
        ("PUT", "/price-lists/1", change, &edit),
        ("PUT", "/price-lists/1/prices", prices, &edit),
        ("GET", "/price-lists", json!(null), &view),
        ("GET", "/price-lists/1/prices", json!(null), &view),
        ("GET", price.as_str(), json!(null), &view),
    ];
    for (method, address, body, allowed) in requests {
        for key in [&view, &edit] {
            let kind = "application/json";
            let body = if method == "GET" {
                String::new()
            } else {
                body.to_string()
            };
            let (status, _) = shop.send(Some(key), method, address, kind, body).await;
            let expected = if key == allowed { 200 } else { 403 };
            assert_eq!(status, expected, "{method} {address}");
        }
    }
}
