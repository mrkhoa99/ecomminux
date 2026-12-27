//! FR-001 to FR-005 and FR-010: staff add and change promotions. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::DeleteCategory;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{euro, in_hours, mistakes, shop};

#[sqlx::test]
async fn a_promotion_is_saved_as_it_was_sent(db: PgPool) {
    let shop = shop(&db).await;
    let (product, _) = shop.product("A").await;
    let category = shop.category("Shirts", None).await;
    let mut promotion = json!({
        "market": "1", "name": " Shirts ", "starts_at": "2027-01-08T00:00:00Z",
        "ends_at": "2027-01-15T00:00:00Z", "percent": "12.5", "products": [product, product],
        "categories": [category], "minimum": euro("100.00"), "most": euro("50.00"), "combines": true
    });
    let (status, saved) = shop.post(&promotion).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved, json!({"id": "1", "version": "1"}));
    promotion["name"] = json!("Shirts");
    promotion["products"] = json!([product]);
    for (field, value) in [("id", json!("1")), ("version", json!("1"))] {
        promotion[field] = value;
    }
    promotion["needs_code"] = json!(false);
    for field in ["amount", "buy", "free"] {
        promotion[field] = Value::Null;
    }
    assert_eq!(shop.get("/promotions/1").await, (200, promotion.clone()));
    // The list does not have the IDs, because there can be thousands.
    let fields = promotion.as_object_mut().unwrap();
    fields.remove("products");
    fields.remove("categories");
    let (_, list) = shop.get("/promotions").await;
    assert_eq!(list["items"], json!([promotion]));

    // What is missing is taken away.
    let edit = json!({"version": "1", "name": "Three", "buy": 2, "free": 1});
    let answer = shop.put("1", &edit).await;
    assert_eq!(answer, (200, json!({"id": "1", "version": "2"})));
    let expected = json!({
        "id": "1", "version": "2", "market": "1", "name": "Three", "starts_at": null, "ends_at": null,
        "percent": null, "amount": null, "buy": 2, "free": 1, "products": [], "categories": [],
        "minimum": null, "most": null, "combines": false, "needs_code": false
    });
    assert_eq!(shop.get("/promotions/1").await, (200, expected));
    // The same again is no change.
    let mut same = edit.clone();
    same["version"] = json!("2");
    let answer = shop.put("1", &same).await;
    assert_eq!(answer, (200, json!({"id": "1", "version": "2"})));
    assert_eq!(shop.changes().await, ["1 created", "1 edited"]);
    assert_eq!(shop.put("1", &edit).await.0, 409);
    assert_eq!(shop.put("9", &edit).await.0, 404);
    assert_eq!(shop.get("/promotions/9").await.0, 404);
}

#[sqlx::test]
async fn mistakes_are_explained(db: PgPool) {
    let shop = shop(&db).await;
    let yen = json!({"amount": "500", "currency": "JPY"});
    let many: Vec<_> = (0..1001).map(|id| id.to_string()).collect();
    for (more, expected) in [
        (json!({}), vec!["percent required"]),
        (
            json!({"market": "9", "percent": "5"}),
            vec!["market unknown"],
        ),
        (json!({"name": " ", "percent": "5"}), vec!["name required"]),
        (
            json!({"name": "a".repeat(101), "percent": "5"}),
            vec!["name too_long"],
        ),
        (
            json!({"name": "a\nb", "percent": "5"}),
            vec!["name invalid"],
        ),
        (json!({"percent": "0"}), vec!["percent invalid"]),
        (json!({"percent": "-5"}), vec!["percent invalid"]),
        (json!({"percent": "100.0001"}), vec!["percent invalid"]),
        (json!({"percent": "1.00001"}), vec!["percent invalid"]),
        (json!({"percent": "ten"}), vec!["percent invalid"]),
        (
            json!({"percent": "5", "amount": euro("5")}),
            vec!["amount too_many"],
        ),
        (
            json!({"percent": "5", "buy": 2, "free": 1}),
            vec!["buy too_many"],
        ),
        (
            json!({"amount": euro("5"), "buy": 2, "free": 1}),
            vec!["buy too_many"],
        ),
        (json!({"amount": euro("0")}), vec!["amount invalid"]),
        (json!({"amount": yen}), vec!["amount wrong_currency"]),
        (
            json!({"amount": euro("5"), "most": euro("5")}),
            vec!["most not_allowed"],
        ),
        (
            json!({"percent": "5", "most": euro("-1")}),
            vec!["most invalid"],
        ),
        (
            json!({"percent": "5", "minimum": euro("0")}),
            vec!["minimum invalid"],
        ),
        (
            json!({"percent": "5", "minimum": yen}),
            vec!["minimum wrong_currency"],
        ),
        (json!({"buy": 2}), vec!["free required"]),
        (json!({"free": 2}), vec!["buy required"]),
        (
            json!({"buy": 0, "free": 1001}),
            vec!["buy invalid", "free invalid"],
        ),
        (
            json!({"percent": "5", "products": ["9"]}),
            vec!["products unknown"],
        ),
        (
            json!({"percent": "5", "categories": ["9"]}),
            vec!["categories unknown"],
        ),
        (
            json!({"percent": "5", "products": many}),
            vec!["products too_many"],
        ),
        (
            json!({"percent": "5", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-08T00:00:00Z"}),
            vec!["ends_at invalid"],
        ),
        (
            json!({"percent": "5", "ends_at": "2200-01-01T00:00:00Z"}),
            vec!["ends_at invalid"],
        ),
    ] {
        let mut promotion = json!({"market": "1", "name": "Sale"});
        for (field, value) in more.as_object().unwrap() {
            promotion[field] = value.clone();
        }
        let (status, answer) = shop.post(&promotion).await;
        assert_eq!(status, 422, "{more}: {answer}");
        assert_eq!(mistakes(&answer), expected, "{more}");
    }
    // The largest values are allowed, and an edit has the same rules.
    let id = shop.add("Free", json!({"percent": "100"})).await;
    shop.add("Many", json!({"buy": 1000, "free": 1000})).await;
    let edit = json!({"version": "1", "name": "Sale", "amount": yen});
    let (status, answer) = shop.put(&id, &edit).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["amount wrong_currency".to_owned()])
    );
}

#[sqlx::test]
async fn a_deleted_category_can_stay(db: PgPool) {
    let shop = shop(&db).await;
    let category = shop.category("Shirts", None).await;
    let more = json!({"percent": "10", "categories": [category]});
    let id = shop.add("Shirts", more).await;
    let delete = json!({"id": category});
    shop.run::<DeleteCategory>(delete).await.unwrap();
    let mut edit = json!({"version": "1", "name": "T-shirts", "percent": "10",
        "starts_at": in_hours(-1), "categories": [category]});
    let (status, answer) = shop.put(&id, &edit).await;
    assert_eq!(status, 200, "{answer}");
    edit["version"] = json!("2");
    edit["categories"] = json!([category, "77"]);
    let (_, answer) = shop.put(&id, &edit).await;
    assert_eq!(mistakes(&answer), ["categories unknown"]);
}

#[sqlx::test]
async fn permissions_and_pages(db: PgPool) {
    let shop = shop(&db).await;
    for name in ["A", "B", "C"] {
        shop.add(name, json!({"percent": "10"})).await;
    }
    let japan = json!({"market": "2", "name": "D", "percent": "10"});
    assert_eq!(shop.post(&japan).await.0, 200);
    let names = |answer: &Value| -> Vec<String> {
        let items = answer["items"].as_array().unwrap().iter();
        items
            .map(|one| one["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let (_, first) = shop.get("/promotions?market=1&limit=2").await;
    assert_eq!(names(&first), ["A", "B"]);
    let next = first["next"].as_str().unwrap();
    let (_, rest) = shop
        .get(&format!("/promotions?market=1&limit=2&after={next}"))
        .await;
    assert_eq!(names(&rest), ["C"]);
    assert_eq!(names(&shop.get("/promotions?market=2").await.1), ["D"]);
    assert_eq!(names(&shop.get("/promotions").await.1).len(), 4);

    let edit = json!({"version": "1", "name": "A", "percent": "20"});
    for (permission, reads, changes) in [
        ("promotion.view", 200, 403),
        ("promotion.edit", 403, 200),
        ("pricing.view", 403, 403),
    ] {
        let key = shop.app(&[permission]).await;
        for address in [
            "/promotions",
            "/promotions/1",
            "/markets/1/discounts?lines=1:1",
        ] {
            let (status, _) = shop.send(&key, "GET", address, None).await;
            assert_eq!(status, reads, "{permission} {address}");
        }
        let (status, _) = shop.send(&key, "PUT", "/promotions/1", Some(&edit)).await;
        assert_eq!(status, changes, "{permission}");
        let (status, _) = shop.send(&key, "POST", "/promotions", Some(&japan)).await;
        assert_eq!(status, changes, "{permission}");
    }
}
