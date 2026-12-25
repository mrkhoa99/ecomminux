//! Values of attributes on products and variants. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, each_kind, problems, shop, t_shirt};

fn field(name: &str, code: &'static str) -> (String, &'static str) {
    (name.to_owned(), code)
}

async fn with_each_kind(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    for attribute in each_kind() {
        shop.add_attribute(attribute).await.unwrap();
    }
    shop
}

async fn add(shop: &Shop, code: &str, owner: &str, required: bool) -> i64 {
    let json = json!({
        "code": code, "name": code, "owner": owner, "kind": "yes_no", "required": required,
    });
    shop.add_attribute(json).await.unwrap().id
}

#[sqlx::test]
async fn each_kind_takes_what_it_allows(db: PgPool) {
    let shop = with_each_kind(&db).await;
    let id = shop.create(book("B")).await.unwrap().id;
    // Sent, and how it is saved.
    let same = |value: Value| (value.clone(), value);
    for (code, (sent, saved)) in [
        ("text", same(json!("12345"))),
        ("text", (json!("  ééééé "), json!("ééééé"))),
        ("text", same(json!("a\nb"))),
        ("number", same(json!("-1.5"))),
        ("number", same(json!("20"))),
        ("number", (json!("020.00"), json!("20"))),
        ("number", (json!(" 1.50 "), json!("1.5"))),
        ("number", same(json!("0.01"))),
        ("number", (json!("-0"), json!("0"))),
        ("yes_no", same(json!(true))),
        ("yes_no", same(json!(false))),
        ("date", same(json!("2024-02-29"))),
        ("choice", same(json!("wool"))),
        ("choices", same(json!(["cotton"]))),
        (
            "choices",
            (json!(["linen", "cotton"]), json!(["cotton", "linen"])),
        ),
    ] {
        shop.edit(id, json!({"attributes": {code: sent}}))
            .await
            .unwrap();
        assert_eq!(shop.read(id).await["attributes"][code], saved, "{code}");
    }
    for (code, sent, problem) in [
        ("text", json!("123456"), "too_long"),
        ("text", json!("a\u{7}"), "invalid"),
        ("text", json!(5), "invalid"),
        ("number", json!("-1.51"), "too_small"),
        ("number", json!("20.01"), "too_large"),
        ("number", json!("1.001"), "invalid"),
        ("number", json!("heavy"), "invalid"),
        ("number", json!(1.25), "invalid"),
        ("number", json!(5), "invalid"),
        ("yes_no", json!("true"), "invalid"),
        ("yes_no", json!(1), "invalid"),
        ("date", json!("2026-02-29"), "invalid"),
        ("date", json!("29.02.2024"), "invalid"),
        ("date", json!(20_240_229), "invalid"),
        ("choice", json!("steel"), "unknown"),
        ("choice", json!("Wool"), "unknown"),
        ("choice", json!(["wool"]), "invalid"),
        ("choices", json!(["wool", "steel"]), "unknown"),
        ("choices", json!(["wool", "wool"]), "invalid"),
        ("choices", json!("wool"), "invalid"),
        ("choices", json!([1]), "invalid"),
        ("colour", json!("red"), "unknown"),
    ] {
        let refused = shop.edit(id, json!({"attributes": {code: sent}})).await;
        let place = format!("attributes.{code}");
        assert_eq!(problems(refused), [field(&place, problem)], "{sent}");
    }
    // Each empty value removes what is there.
    for (code, empty) in [
        ("text", json!("  ")),
        ("number", json!("")),
        ("yes_no", json!(null)),
        ("date", json!("")),
        ("choice", json!(null)),
        ("choices", json!([])),
    ] {
        shop.edit(id, json!({"attributes": {code: empty}}))
            .await
            .unwrap();
    }
    assert_eq!(shop.read(id).await["attributes"], json!({}));
}

#[sqlx::test]
async fn values_are_saved_with_the_product(db: PgPool) {
    let shop = with_each_kind(&db).await;
    let mut new = book("B");
    new["attributes"] = json!({"choice": "wool", "number": "1.25"});
    let id = shop.create(new).await.unwrap().id;
    let edit = json!({"name": "Novel", "attributes": {"number": "2", "text": "New"}});
    shop.edit(id, edit.clone()).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(product["name"], "Novel");
    let values = json!({"choice": "wool", "number": "2", "text": "New"});
    assert_eq!(product["attributes"], values);
    // The same again changes nothing.
    shop.edit(id, edit).await.unwrap();
    assert_eq!(shop.version(id).await, 2);
    assert_eq!(shop.changes(id).await, ["created", "edited"]);

    let wrong = json!({
        "name": "", "attributes": {"number": "heavy", "choice": "steel", "text": "x"},
        "variants": [{"sku": "", "attributes": {"number": "1"}}],
    });
    let found = problems(shop.edit(id, wrong).await);
    for expected in [
        field("name", "required"),
        field("attributes.number", "invalid"),
        field("attributes.choice", "unknown"),
        field("variants[0].sku", "required"),
        field("variants[0].attributes.number", "unknown"),
    ] {
        assert!(found.contains(&expected), "{expected:?} {found:?}");
    }
    assert_eq!(shop.read(id).await, product);
}

#[sqlx::test]
async fn each_variant_has_its_own_values(db: PgPool) {
    let shop = with_each_kind(&db).await;
    add(&shop, "washable", "variant", false).await;
    let weight = json!({"code": "weight", "name": "W", "owner": "variant", "kind": "number"});
    shop.add_attribute(weight).await.unwrap();
    let mut shirt = t_shirt("TS");
    for (n, variant) in shirt["variants"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        variant["attributes"] = json!({"weight": format!("0.{}", n + 1), "washable": n > 1});
    }
    let id = shop.create(shirt).await.unwrap().id;
    let values = async || {
        let product = shop.read(id).await;
        let variants = product["variants"].as_array().unwrap().iter();
        variants
            .map(|v| v["attributes"].clone())
            .collect::<Vec<_>>()
    };
    let mut expected = vec![
        json!({"weight": "0.1", "washable": false}),
        json!({"weight": "0.2", "washable": false}),
        json!({"weight": "0.3", "washable": true}),
        json!({"weight": "0.4", "washable": true}),
    ];
    assert_eq!(values().await, expected);
    let product = shop.read(id).await;
    let of = |n: usize| product["variants"][n]["id"].clone();
    let edit = json!({"variants": [
        {"id": of(2), "attributes": {"weight": "3"}},
        {"id": of(0), "attributes": {"washable": null}},
        {"id": of(3), "barcode": "1"},
    ]});
    shop.edit(id, edit).await.unwrap();
    expected[2]["weight"] = json!("3");
    expected[0] = json!({"weight": "0.1"});
    assert_eq!(values().await, expected);
    let wrong = json!({
        "attributes": {"weight": "1"},
        "variants": [{"id": of(1), "attributes": {"text": "x", "weight": "x"}}],
    });
    assert_eq!(
        problems(shop.edit(id, wrong).await),
        [
            field("attributes.weight", "unknown"),
            field("variants[0].attributes.text", "unknown"),
            field("variants[0].attributes.weight", "invalid"),
        ]
    );
}

#[sqlx::test]
async fn a_product_on_sale_needs_required_values(db: PgPool) {
    let shop = shop(&db).await;
    add(&shop, "checked", "product", true).await;
    add(&shop, "washable", "variant", true).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    shop.edit(id, json!({"name": "Draft"})).await.unwrap();
    let product = shop.read(id).await;
    let of = |n: usize| product["variants"][n]["id"].clone();
    // An archived variant needs nothing.
    let archive = json!({"variants": [{"id": of(1), "archived": true}]});
    shop.edit(id, archive).await.unwrap();
    let missing = |n: usize| field(&format!("variants[{n}].attributes.washable"), "required");
    assert_eq!(
        problems(shop.set_state(id, "active").await),
        [
            field("attributes.checked", "required"),
            missing(0),
            missing(2),
            missing(3)
        ]
    );
    // `false` is a value too.
    let value = |n: usize| json!({"id": of(n), "attributes": {"washable": false}});
    let fill =
        json!({"attributes": {"checked": false}, "variants": [value(0), value(2), value(3)]});
    shop.edit(id, fill).await.unwrap();
    shop.set_state(id, "active").await.unwrap();

    let remove = json!({
        "attributes": {"checked": null},
        "variants": [{"id": of(2), "attributes": {"washable": null}}],
    });
    let refused = problems(shop.edit(id, remove).await);
    assert_eq!(
        refused,
        [field("attributes.checked", "required"), missing(0)]
    );
    let restore = json!({"variants": [{"id": of(0)}, {"id": of(1), "archived": false}]});
    assert_eq!(problems(shop.edit(id, restore).await), [missing(1)]);
    let new = json!({"sku": "TS-NEW", "values": {"Size": "L", "Colour": "Blue"}});
    let mut options = product["options"].clone();
    let sizes = options[0]["values"].as_array_mut().unwrap();
    sizes.push(json!({"value": "L"}));
    let add = json!({"options": options, "variants": [new]});
    assert_eq!(problems(shop.edit(id, add).await), [missing(0)]);
    // As a draft, it can lose them again.
    shop.set_state(id, "draft").await.unwrap();
    shop.edit(id, json!({"attributes": {"checked": null}}))
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_later_required_attribute_does_not_stop_old_products(db: PgPool) {
    let shop = shop(&db).await;
    let checked = add(&shop, "checked", "product", false).await;
    add(&shop, "washable", "variant", false).await;
    let id = shop.create(book("B")).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    shop.edit_attribute(checked, json!({"required": true}))
        .await
        .unwrap();
    let later = add(&shop, "later", "variant", true).await;
    assert_eq!(shop.read(id).await["state"], "active");
    let variant = shop.read(id).await["variants"][0]["id"].clone();
    let edit = json!({"name": "New", "variants": [{"id": variant, "barcode": "1"}]});
    shop.edit(id, edit).await.unwrap();
    // A value that is there cannot be removed.
    let set = |value: Value| json!({"attributes": {"checked": value}});
    shop.edit(id, set(json!(true))).await.unwrap();
    let refused = problems(shop.edit(id, set(json!(null))).await);
    assert_eq!(refused, [field("attributes.checked", "required")]);
    // An archived attribute is not required.
    shop.edit_attribute(checked, json!({"archived": true}))
        .await
        .unwrap();
    shop.edit_attribute(later, json!({"archived": true}))
        .await
        .unwrap();
    let other = shop.create(book("C")).await.unwrap().id;
    shop.set_state(other, "active").await.unwrap();
}
