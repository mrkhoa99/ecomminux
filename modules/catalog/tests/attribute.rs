//! Staff add, change and retire attributes. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::EditAttribute;
use ecomminux_kernel::command::Version;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, each_kind, problems, shop};

fn field(name: &str, code: &'static str) -> (String, &'static str) {
    (name.to_owned(), code)
}

async fn attribute(shop: &Shop, id: i64) -> Value {
    shop.get(&format!("/attributes/{id}")).await
}

async fn codes(shop: &Shop, query: &str) -> Vec<String> {
    let page = shop.get(&format!("/attributes?{query}")).await;
    let items = page["items"].as_array().unwrap().iter();
    items.map(|item| support::text(&item["code"])).collect()
}

/// A shop with one attribute of each kind, and their IDs in the order of `each_kind`.
async fn with_each_kind(db: &PgPool) -> (Shop, Vec<i64>) {
    let shop = shop(db).await;
    let mut ids = Vec::new();
    for attribute in each_kind() {
        ids.push(shop.add_attribute(attribute).await.unwrap().id);
    }
    (shop, ids)
}

/// A product with these values.
async fn product(shop: &Shop, sku: &str, values: Value) -> i64 {
    let mut product = book(sku);
    product["attributes"] = values;
    shop.create(product).await.unwrap().id
}

async fn attribute_changes(shop: &Shop, id: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT action FROM kernel.change WHERE kind = 'catalog.attribute' AND record_id = $1
         ORDER BY id",
    )
    .bind(id)
    .fetch_all(shop.database.read())
    .await
    .unwrap()
}

#[sqlx::test]
async fn each_kind_is_added_and_listed(db: PgPool) {
    let (shop, ids) = with_each_kind(&db).await;
    let page = shop.get("/attributes").await;
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 6);
    for (sent, shown) in each_kind().iter().zip(items) {
        for (name, value) in sent.as_object().unwrap() {
            assert_eq!(&shown[name], value);
        }
        assert_eq!(
            (&shown["required"], &shown["public"], &shown["archived"]),
            (&json!(false), &json!(false), &json!(false))
        );
    }
    let plain = |kind: &str| json!({"code": format!("p_{kind}"), "name": "P", "owner": "variant", "kind": kind});
    let text = shop.add_attribute(plain("text")).await.unwrap().id;
    assert_eq!(attribute(&shop, text).await["max_length"], 10_000);
    let number = shop.add_attribute(plain("number")).await.unwrap().id;
    assert_eq!(attribute(&shop, number).await["decimals"], 10);

    shop.edit_attribute(ids[0], json!({"archived": true}))
        .await
        .unwrap();
    assert_eq!(codes(&shop, "owner=variant").await, ["p_text", "p_number"]);
    assert_eq!(codes(&shop, "code=text").await, ["text"]);
    assert_eq!(codes(&shop, "archived=true").await, ["text"]);
    assert_eq!(codes(&shop, "").await.len(), 7);
    let first = shop.get("/attributes?limit=2").await;
    let after = support::text(&first["next"]);
    let next = codes(&shop, &format!("limit=2&after={after}")).await;
    assert_eq!(next, ["date", "choice"]);
}

#[sqlx::test]
async fn all_problems_are_named_together(db: PgPool) {
    let shop = shop(&db).await;
    let weight = json!({"code": "weight", "name": "Weight", "owner": "variant", "kind": "number"});
    shop.add_attribute(weight.clone()).await.unwrap();
    let mut wrong = weight;
    wrong["name"] = json!(" ");
    wrong["min"] = json!("5");
    wrong["max"] = json!("4.99");
    assert_eq!(
        problems(shop.add_attribute(wrong).await),
        [
            field("code", "taken"),
            field("name", "required"),
            field("min", "invalid")
        ]
    );
    assert_eq!(codes(&shop, "").await, ["weight"]);

    let add = async |kind: &str, code: &str, rules: Value| {
        let mut json = json!({"code": code, "name": "X", "owner": "product", "kind": kind});
        let rules = rules.as_object().unwrap().clone();
        json.as_object_mut().unwrap().extend(rules);
        problems(shop.add_attribute(json).await)
    };
    let long = "a".repeat(41);
    for code in ["", "Material", "1a", "_a", "a-b", "é", &long] {
        assert_eq!(
            add("text", code, json!({})).await,
            [field("code", "invalid")]
        );
    }
    let not_for_text = json!({"unit": "kg", "min": "1", "max": "2", "decimals": 1, "choices": []});
    let wrong = add("text", "x", not_for_text).await;
    let fields: Vec<_> = wrong.iter().map(|(field, _)| field.as_str()).collect();
    assert_eq!(fields, ["unit", "min", "max", "decimals", "choices"]);
    for kind in ["number", "yes_no", "date"] {
        let wrong = add(kind, "x", json!({"max_length": 5})).await;
        assert_eq!(wrong, [field("max_length", "invalid")]);
    }
    for length in [0, 10_001] {
        let wrong = add("text", "x", json!({"max_length": length})).await;
        assert_eq!(wrong, [field("max_length", "invalid")]);
    }
    let wrong = add(
        "number",
        "x",
        json!({"decimals": 11, "min": "a", "max": "1e3"}),
    )
    .await;
    let expected = ["decimals", "min", "max"].map(|name| field(name, "invalid"));
    assert_eq!(wrong, expected);
    assert_eq!(
        add("choice", "x", json!({})).await,
        [field("choices", "required")]
    );
    assert_eq!(
        add("choices", "x", json!({"choices": []})).await,
        [field("choices", "required")]
    );
    let choice = |code: &str, name: &str| json!({"code": code, "name": name});
    let list = [
        choice("a", "A"),
        choice("a", "B"),
        choice("C", "a"),
        choice("d", ""),
    ];
    assert_eq!(
        add("choice", "x", json!({"choices": list})).await,
        [
            field("choices[1].code", "repeated"),
            field("choices[2].code", "invalid"),
            field("choices[2].name", "repeated"),
            field("choices[3].name", "required"),
        ]
    );
    let many = |count: usize| -> Vec<_> {
        (0..count)
            .map(|n| choice(&n.to_string(), &n.to_string()))
            .collect()
    };
    let wrong = add("choice", "x", json!({"choices": many(1001)})).await;
    assert_eq!(wrong, [field("choices", "too_many")]);
    let most = json!({"code": "most", "name": "Most", "owner": "product", "kind": "choice", "choices": many(1000)});
    shop.add_attribute(most).await.unwrap();
}

#[sqlx::test]
async fn a_shop_has_at_most_500_attributes(db: PgPool) {
    let shop = shop(&db).await;
    let add = |code: &str| json!({"code": code, "name": "X", "owner": "product", "kind": "text"});
    let id = shop.add_attribute(add("first")).await.unwrap().id;
    sqlx::raw_sql(
        "INSERT INTO catalog.attribute (code, name, owner, kind, choices, required, public)
         SELECT 'a' || n, 'A', 'product', 'yes_no', '[]', false, false FROM generate_series(1, 498) n",
    )
    .execute(&db)
    .await
    .unwrap();
    shop.add_attribute(add("last")).await.unwrap();
    let refused = shop.add_attribute(add("more")).await.unwrap_err();
    assert_eq!(refused.kind(), "conflict");
    shop.edit_attribute(id, json!({"archived": true}))
        .await
        .unwrap();
    shop.add_attribute(add("more")).await.unwrap();
    let restore = shop.edit_attribute(id, json!({"archived": false})).await;
    assert_eq!(restore.unwrap_err().kind(), "conflict");
}

#[sqlx::test]
async fn a_renamed_choice_keeps_its_products(db: PgPool) {
    let (shop, ids) = with_each_kind(&db).await;
    let linen = product(&shop, "L", json!({"choice": "linen"})).await;
    let choices = json!([
        {"code": "silk", "name": "Silk"}, {"code": "linen", "name": "Flax linen"},
        {"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"},
    ]);
    let edit = json!({"name": "Material", "choices": choices, "required": true, "public": true});
    let saved = shop.edit_attribute(ids[4], edit.clone()).await.unwrap();
    assert_eq!(saved.version, Version::new(2));
    let shown = attribute(&shop, ids[4]).await;
    for name in ["name", "choices", "required", "public"] {
        assert_eq!(shown[name], edit[name]);
    }
    assert_eq!(
        shop.read(linen).await["attributes"],
        json!({"choice": "linen"})
    );
    // The product itself has not changed.
    assert_eq!(shop.version(linen).await, 1);

    // The same again changes nothing.
    let same = shop.edit_attribute(ids[4], edit).await.unwrap();
    assert_eq!(same.version, Version::new(2));
    assert_eq!(
        attribute_changes(&shop, ids[4]).await,
        ["created", "edited"]
    );
    let old = json!({"id": ids[4].to_string(), "version": "1", "name": "Old"});
    let refused = shop.run::<EditAttribute>(old).await.unwrap_err();
    assert_eq!(refused.kind(), "conflict");
}

#[sqlx::test]
async fn a_stricter_rule_needs_products_that_follow_it(db: PgPool) {
    let (shop, ids) = with_each_kind(&db).await;
    let high = json!({
        "text": "12345", "number": "10.25", "choice": "wool", "choices": ["cotton", "wool"],
    });
    product(&shop, "A", high.clone()).await;
    let archived = product(&shop, "B", high).await;
    shop.set_state(archived, "archived").await.unwrap();
    product(
        &shop,
        "C",
        json!({"text": "1", "number": "1", "choices": ["cotton"]}),
    )
    .await;
    product(&shop, "D", json!({})).await;

    let without_wool =
        json!([{"code": "cotton", "name": "Cotton"}, {"code": "linen", "name": "Linen"}]);
    let without_linen =
        json!([{"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"}]);
    for (id, name, too_strict, allowed) in [
        (ids[0], "max_length", json!(4), json!(5)),
        (ids[1], "min", json!("1.01"), json!("1")),
        (ids[1], "max", json!("10.2499"), json!("10.25")),
        (ids[1], "decimals", json!(1), json!(2)),
        (
            ids[4],
            "choices",
            without_wool.clone(),
            without_linen.clone(),
        ),
        (ids[5], "choices", without_wool, without_linen),
    ] {
        let before = attribute(&shop, id).await;
        let refused = shop.edit_attribute(id, json!({name: too_strict})).await;
        let count = if name == "min" { "1" } else { "2" };
        let Err(ecomminux_kernel::command::CommandError::Invalid(list)) = &refused else {
            panic!("{refused:?}")
        };
        let message = &list.iter().next().unwrap().message;
        assert!(
            message.ends_with(&format!(": {count}")),
            "{name}: {message}"
        );
        assert_eq!(problems(refused), [field(name, "in_use")]);
        assert_eq!(attribute(&shop, id).await, before);
        shop.edit_attribute(id, json!({name: allowed}))
            .await
            .unwrap();
        assert_eq!(attribute(&shop, id).await[name], allowed);
    }
    // Less strict is always accepted, also no limit at all.
    let free = json!({"min": "", "max": "", "unit": "", "decimals": 10});
    shop.edit_attribute(ids[1], free).await.unwrap();
    let shown = attribute(&shop, ids[1]).await;
    assert_eq!(
        (&shown["min"], &shown["max"], &shown["unit"]),
        (&json!(null), &json!(null), &json!(null))
    );
    // A first limit is stricter than none.
    let refused = shop
        .edit_attribute(ids[1], json!({"min": "2", "max": "9"}))
        .await;
    assert_eq!(
        problems(refused),
        [field("min", "in_use"), field("max", "in_use")]
    );
}

#[sqlx::test]
async fn values_of_variants_count_once_for_each_product(db: PgPool) {
    let shop = shop(&db).await;
    let weight = json!({"code": "weight", "name": "Weight", "owner": "variant", "kind": "number"});
    let id = shop.add_attribute(weight).await.unwrap().id;
    let mut shirt = support::t_shirt("TS");
    for variant in shirt["variants"].as_array_mut().unwrap() {
        variant["attributes"] = json!({"weight": "0.2"});
    }
    shop.create(shirt).await.unwrap();
    let refused = shop.edit_attribute(id, json!({"max": "0.1"})).await;
    let shown = format!("{refused:?}");
    assert!(shown.contains("does not allow: 1"), "{shown}");
}

#[sqlx::test]
async fn an_archived_attribute_comes_back_with_its_values(db: PgPool) {
    let (shop, ids) = with_each_kind(&db).await;
    let values = json!({"text": "Soft", "number": "1"});
    let id = product(&shop, "A", values.clone()).await;
    shop.edit_attribute(ids[0], json!({"archived": true}))
        .await
        .unwrap();
    assert_eq!(shop.read(id).await["attributes"], json!({"number": "1"}));
    for value in [json!("Hard"), json!(null)] {
        let refused = shop.edit(id, json!({"attributes": {"text": value}})).await;
        assert_eq!(problems(refused), [field("attributes.text", "unknown")]);
    }
    // Other changes of the product keep the hidden value.
    let edit = json!({"name": "New", "attributes": {"number": "2"}});
    shop.edit(id, edit).await.unwrap();
    shop.set_state(id, "active").await.unwrap();

    let code = json!({"code": "text", "name": "Text", "owner": "product", "kind": "text"});
    assert_eq!(
        problems(shop.add_attribute(code).await),
        [field("code", "taken")]
    );
    for change in [
        json!({"name": "New"}),
        json!({"archived": false, "max_length": 1}),
    ] {
        let refused = shop.edit_attribute(ids[0], change).await.unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }
    shop.edit_attribute(ids[0], json!({"archived": false}))
        .await
        .unwrap();
    assert_eq!(
        shop.read(id).await["attributes"],
        json!({"number": "2", "text": "Soft"})
    );
    let actions = attribute_changes(&shop, ids[0]).await;
    assert_eq!(actions, ["created", "archived", "restored"]);
}
