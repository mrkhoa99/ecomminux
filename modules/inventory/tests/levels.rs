//! FR-001 to FR-007, FR-009 and FR-010: staff count and correct stock. Written from the spec, before the code. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::SetProductState;
use inventory::api::{locations, stock_levels};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{empty_shop, mistakes, shop};

#[sqlx::test]
async fn locations_have_a_code_and_a_name(db: PgPool) {
    let shop = empty_shop(&db).await;
    let paris = json!({"code": "paris", "name": " Warehouse "});
    let saved = json!({"id": "1", "version": "1"});
    assert_eq!(shop.send("POST", "/locations", &paris).await, (200, saved));
    let long = "a".repeat(41);
    for (location, expected) in [
        (json!({"code": "paris", "name": "Two"}), vec!["code taken"]),
        (
            json!({"code": "Paris", "name": "Two"}),
            vec!["code invalid"],
        ),
        (
            json!({"code": "", "name": ""}),
            vec!["code invalid", "name required"],
        ),
        (
            json!({"code": long, "name": "a".repeat(101)}),
            vec!["code invalid", "name too_long"],
        ),
        (json!({"code": "two", "name": "a\nb"}), vec!["name invalid"]),
    ] {
        let (status, answer) = shop.send("POST", "/locations", &location).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, expected.iter().map(ToString::to_string).collect())
        );
    }
    let longest = json!({"code": "a".repeat(40), "name": "a".repeat(100)});
    assert_eq!(shop.send("POST", "/locations", &longest).await.0, 200);

    let edit = json!({"version": "1", "name": "Paris"});
    let saved = json!({"id": "1", "version": "2"});
    assert_eq!(
        shop.send("PUT", "/locations/1", &edit).await,
        (200, saved.clone())
    );
    assert_eq!(shop.send("PUT", "/locations/1", &edit).await.0, 409);
    let same = json!({"version": "2", "name": "Paris"});
    assert_eq!(shop.send("PUT", "/locations/1", &same).await, (200, saved));
    assert_eq!(shop.send("PUT", "/locations/99", &same).await.0, 404);
    let code = json!({"version": "2", "name": "Paris", "code": "other"});
    let (_, answer) = shop.send("PUT", "/locations/1", &code).await;
    assert_eq!(mistakes(&answer), ["code unknown_field"]);
    let (_, list) = shop.get("/locations?limit=1").await;
    let paris = json!({"id": "1", "version": "2", "code": "paris", "name": "Paris"});
    assert_eq!(list["items"], json!([paris]));
    let (_, list) = shop
        .get(&format!(
            "/locations?after={}",
            list["next"].as_str().unwrap()
        ))
        .await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let log = shop.log().await;
    assert_eq!(log[0], "inventory.location 1 created");
    assert_eq!(log[2..], ["inventory.location 1 edited"]);
}

#[sqlx::test]
async fn counts_and_corrections(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M", "L"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    let (status, saved) = shop.count("1", &[(m, 0, 0), (s, 12, 0)]).await;
    let expected = json!({"levels": [
        {"variant": m, "quantity": 0, "version": "1"}, {"variant": s, "quantity": 12, "version": "1"}
    ]});
    assert_eq!((status, saved), (200, expected));
    // Lyon and L have no level, which is not zero.
    assert_eq!(shop.levels(&product).await, ["S 1 12", "M 1 0"]);
    assert_eq!(shop.correct("1", "damaged", &[(s, -2)]).await.0, 200);
    let (_, saved) = shop.correct("1", "received", &[(s, 50), (m, 3)]).await;
    let expected = json!({"levels": [
        {"variant": s, "quantity": 60, "version": "3"}, {"variant": m, "quantity": 3, "version": "2"}
    ]});
    assert_eq!(saved, expected);
    assert_eq!(shop.correct("2", "received", &[(s, 5)]).await.0, 200);
    assert_eq!(shop.levels(&product).await, ["S 1 60", "S 2 5", "M 1 3"]);

    // Somebody has read the version 2, and the level has changed since then. Nothing is saved.
    assert_eq!(shop.count("1", &[(m, 7, 2), (s, 9, 2)]).await.0, 409);
    assert_eq!(shop.count("1", &[(s, 9, 0)]).await.0, 409);
    assert_eq!(shop.count("1", &[(&ids[2], 9, 1)]).await.0, 409);
    assert_eq!(shop.levels(&product).await, ["S 1 60", "S 2 5", "M 1 3"]);
    // The same count is no change.
    let (_, saved) = shop.count("1", &[(s, 60, 3), (m, 4, 2)]).await;
    assert_eq!(saved["levels"][0]["version"], "3");
    assert_eq!(saved["levels"][1]["version"], "3");
    let expected = [
        "2 5 = 5 received",
        "1 50 = 60 received",
        "1 -2 = 10 damaged",
        "1 12 = 12 counted",
    ];
    assert_eq!(shop.history(s).await, expected);
    let expected = ["1 1 = 4 counted", "1 3 = 3 received", "1 0 = 0 counted"];
    assert_eq!(shop.history(m).await, expected);
    shop.check_history().await;

    let log = shop.log().await;
    let own = format!("inventory.variant {m} stock_changed");
    assert_eq!(log.iter().filter(|one| **one == own).count(), 3);
    let own = format!("inventory.variant {s} stock_changed");
    assert_eq!(log.iter().filter(|one| **one == own).count(), 4);

    let id = |text: &str| text.parse::<i64>().unwrap();
    let found = stock_levels(shop.database.read(), &[id(s), id(&ids[2])]).await;
    let found = found.unwrap().into_iter();
    let found: Vec<_> = found
        .map(|one| (one.variant, one.location, one.quantity))
        .collect();
    assert_eq!(found, [(id(s), 1, 60), (id(s), 2, 5)]);
    let all = locations(shop.database.read()).await.unwrap().into_iter();
    let all: Vec<_> = all.map(|one| (one.id, one.code, one.name)).collect();
    let text = str::to_owned;
    assert_eq!(
        all,
        [
            (1, text("paris"), text("Paris")),
            (2, text("lyon"), text("Lyon"))
        ]
    );
}

#[sqlx::test]
async fn mistakes_change_nothing(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    shop.count("1", &[(s, 1, 0)]).await;
    let most = 1_000_000_000;
    for (levels, expected) in [
        (vec![], vec!["levels required"]),
        (
            vec![(m, 5, 0), ("999", 5, 0)],
            vec!["levels[1].variant unknown"],
        ),
        (
            vec![(m, 5, 0), (m, 6, 0)],
            vec!["levels[1].variant repeated"],
        ),
        (
            vec![(m, -1, 0), (s, most + 1, 1)],
            vec!["levels[0].quantity invalid", "levels[1].quantity invalid"],
        ),
        (vec![(m, 5, 0); 1001], vec!["levels too_many"]),
    ] {
        let (status, answer) = shop.count("1", &levels).await;
        assert_eq!(status, 422, "{expected:?} {answer}");
        assert_eq!(mistakes(&answer), expected);
    }
    for (reason, changes, expected) in [
        ("lost", vec![], vec!["changes required"]),
        ("lost", vec![(s, -2)], vec!["changes[0].change not_enough"]),
        (
            "lost",
            vec![(m, -1), (s, -1)],
            vec!["changes[0].change not_enough"],
        ),
        (
            "other",
            vec![(m, 1), (s, most)],
            vec!["changes[1].change too_large"],
        ),
        ("other", vec![(s, 0)], vec!["changes[0].change invalid"]),
        (
            "other",
            vec![(s, most + 1)],
            vec!["changes[0].change invalid"],
        ),
        (
            "other",
            vec![(s, -most - 1)],
            vec!["changes[0].change invalid"],
        ),
        (
            "lost",
            vec![(s, 1)],
            vec!["changes[0].change wrong_direction"],
        ),
        (
            "damaged",
            vec![(s, 1)],
            vec!["changes[0].change wrong_direction"],
        ),
        (
            "received",
            vec![(m, 1), (s, -1)],
            vec!["changes[1].change wrong_direction"],
        ),
        (
            "returned",
            vec![(s, -1)],
            vec!["changes[0].change wrong_direction"],
        ),
        (
            "other",
            vec![(s, 1), (s, 1)],
            vec!["changes[1].variant repeated"],
        ),
        (
            "other",
            vec![("999", 1)],
            vec!["changes[0].variant unknown"],
        ),
        ("other", vec![(s, 1); 1001], vec!["changes too_many"]),
    ] {
        let (status, answer) = shop.correct("1", reason, &changes).await;
        assert_eq!(status, 422, "{expected:?} {answer}");
        assert_eq!(mistakes(&answer), expected);
    }
    for reason in ["counted", "loaded", "shipped"] {
        assert_eq!(
            shop.correct("1", reason, &[(s, 1)]).await.0,
            422,
            "{reason}"
        );
    }
    let (_, answer) = shop.count("1", &vec![("999", -1, 0); 1000]).await;
    assert_eq!(mistakes(&answer).len(), 20);
    assert_eq!(shop.count("9", &[(m, 5, 0)]).await.0, 404);
    assert_eq!(shop.correct("9", "other", &[(m, 5)]).await.0, 404);
    assert_eq!(shop.levels(&product).await, ["S 1 1"]);
    assert_eq!(shop.history(m).await.len(), 0);

    // The limits themselves are allowed.
    assert_eq!(
        shop.correct("1", "other", &[(s, -1), (m, most)]).await.0,
        200
    );
    assert_eq!(
        shop.correct("1", "other", &[(m, -most), (s, 1)]).await.0,
        200
    );
    assert_eq!(shop.count("1", &[(s, most, 3)]).await.0, 200);
    assert_eq!(shop.levels(&product).await, ["S 1 1000000000", "M 1 0"]);
    shop.check_history().await;
}

#[sqlx::test]
async fn notes_and_pages_of_the_history(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    let s = &ids[0];
    let count = json!({"levels": [{"variant": s, "quantity": 5}], "note": " Inventory 2027 "});
    assert_eq!(shop.send("PUT", "/locations/1/levels", &count).await.0, 200);
    let change = |note: &str| json!({"changes": [{"variant": s, "change": -1}], "reason": "lost", "note": note});
    assert_eq!(
        shop.send("POST", "/locations/1/changes", &change(" "))
            .await
            .0,
        200
    );
    let (_, answer) = shop
        .send("POST", "/locations/1/changes", &change(&"é".repeat(201)))
        .await;
    assert_eq!(mistakes(&answer), ["note too_long"]);
    let longest = change(&"é".repeat(200));
    assert_eq!(
        shop.send("POST", "/locations/2/changes", &longest).await.0,
        422
    );
    assert_eq!(
        shop.send("POST", "/locations/1/changes", &longest).await.0,
        200
    );
    shop.correct("2", "received", &[(s, 9)]).await;

    let address = format!("/variants/{s}/changes");
    let (_, page) = shop.get(&format!("{address}?limit=3")).await;
    let items = page["items"].as_array().unwrap();
    assert_eq!(items[1]["note"], "é".repeat(200));
    assert_eq!(items[2]["note"], Value::Null);
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop.get(&format!("{address}?limit=3&after={next}")).await;
    let mut last = page["items"][0].clone();
    let at = last.as_object_mut().unwrap().remove("at").unwrap();
    assert!(at.as_str().unwrap().starts_with("20"), "{at}");
    let expected = json!({"id": "1", "location": "1", "change": 5, "quantity": 5, "reason": "counted", "order": null,
        "note": "Inventory 2027"});
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(last, expected);
    let (_, page) = shop.get(&format!("{address}?location=2")).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(shop.get("/variants/999/changes").await.0, 404);
}

#[sqlx::test]
async fn levels_of_a_location(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M", "L"]).await;
    let all: Vec<_> = ids.iter().map(|id| (id.as_str(), 4, 0)).collect();
    shop.count("2", &all).await;
    shop.count("1", &all[..1]).await;
    let archive = json!({"id": product, "version": "2", "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    // The goods are still there.
    assert_eq!(shop.levels(&product).await.len(), 4);
    let (_, page) = shop.get("/locations/2/levels?limit=2").await;
    let first = json!({"variant": ids[0], "product": product, "sku": "S", "quantity": 4, "reserved": 0, "version": "1"});
    assert_eq!(page["items"][0], first);
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop
        .get(&format!("/locations/2/levels?limit=2&after={next}"))
        .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["sku"], "L");
    let (_, page) = shop.get("/locations/1/levels").await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(shop.get("/locations/9/levels").await.0, 404);
    assert_eq!(shop.get("/products/99/levels").await.0, 404);
    let (empty, ids) = shop.product(&["X"]).await;
    let (_, answer) = shop.get(&format!("/products/{empty}/levels")).await;
    assert_eq!(
        answer,
        json!({"variants": [{"id": ids[0], "sku": "X", "levels": []}]})
    );
}

#[sqlx::test]
async fn permissions_and_requests_sent_twice(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S"]).await;
    let kind = "application/json";
    let change = json!({"changes": [{"variant": ids[0], "change": 3}], "reason": "received"});
    for _ in 0..2 {
        let sent = shop.request(
            &shop.key,
            "POST",
            "/locations/1/changes",
            kind,
            Some("same"),
            change.to_string(),
        );
        assert_eq!(sent.await.0, 200);
    }
    assert_eq!(shop.levels(&product).await, ["S 1 3"]);

    let level = json!({"levels": [{"variant": ids[0], "quantity": 3, "version": "1"}]});
    let line = json!({"sku": "S", "levels": {"paris": 3}});
    let location = json!({"version": "1", "name": "Paris"});
    let new = json!({"code": "new", "name": "New"});
    let requests = [
        (
            "inventory.view",
            "GET",
            "/locations".to_owned(),
            Value::Null,
        ),
        (
            "inventory.view",
            "GET",
            "/locations/1/levels".to_owned(),
            Value::Null,
        ),
        (
            "inventory.view",
            "GET",
            format!("/products/{product}/levels"),
            Value::Null,
        ),
        (
            "inventory.view",
            "GET",
            format!("/variants/{}/changes", ids[0]),
            Value::Null,
        ),
        (
            "inventory.edit",
            "PUT",
            "/locations/1/levels".to_owned(),
            level,
        ),
        (
            "inventory.edit",
            "POST",
            "/locations/1/changes".to_owned(),
            change,
        ),
        ("inventory.edit", "POST", "/levels".to_owned(), line),
        (
            "inventory.manage_locations",
            "POST",
            "/locations".to_owned(),
            new,
        ),
        (
            "inventory.manage_locations",
            "PUT",
            "/locations/1".to_owned(),
            location,
        ),
    ];
    for permission in [
        "inventory.view",
        "inventory.edit",
        "inventory.manage_locations",
    ] {
        let key = shop.app(&[permission]).await;
        for (needed, method, address, body) in &requests {
            let kind = if address == "/levels" {
                "application/jsonl"
            } else {
                kind
            };
            let sent = shop.request(&key, method, address, kind, None, body.to_string());
            let expected = if *needed == permission { 200 } else { 403 };
            assert_eq!(sent.await.0, expected, "{permission} {method} {address}");
        }
    }
}
