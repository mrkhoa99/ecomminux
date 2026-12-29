//! Values for a market, channel or language. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddChannel, AddLanguage, AddMarket, AddProductType, EditChannel, EditProductType,
    SavedSpecialValues, SetSpecialValues,
};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, each_kind, field, problems, shop, text};

/// Market 1 with the channels 1 and 2, and market 2 with the channel 3. Everything is closed.
async fn places(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    for code in ["us", "ch"] {
        let market = json!({"code": code, "name": code, "currency": "USD"});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    for (code, market) in [("web", "1"), ("app", "1"), ("ch_web", "2")] {
        let channel = json!({"code": code, "name": code, "market": market});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    shop
}

async fn add_languages(shop: &Shop, codes: &[&str]) {
    for code in codes {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
}

type Saved = Result<SavedSpecialValues, CommandError>;

/// `place` has `market`, `channel` and `language`, and `values` the rest. Changes the newest version.
async fn set(shop: &Shop, id: i64, place: &Value, values: &Value) -> Saved {
    let mut json = json!({"id": id.to_string()});
    let mut query = String::new();
    for (name, value) in place.as_object().unwrap() {
        json[name] = value.clone();
        query = format!("{query}&{name}={}", text(value));
    }
    let list = shop
        .get(&format!("/products/{id}/special-values?limit=100{query}"))
        .await;
    let own = |v: &&Value| {
        // Without a language, the list has all of them. In these tests, English is the main one.
        let is_language =
            place.get("language").is_some() || v["language"].is_null() || v["language"] == "en";
        let is_same = |field: &&str| v[*field] == *place.get(*field).unwrap_or(&Value::Null);
        is_language && ["market", "channel"].iter().all(is_same)
    };
    let items = list["items"].as_array().unwrap();
    if let Some(old) = items.iter().find(own) {
        json["version"] = old["version"].clone();
    }
    for (name, value) in values.as_object().unwrap() {
        json[name] = value.clone();
    }
    shop.run::<SetSpecialValues>(json).await
}

async fn read(shop: &Shop, id: i64, query: &str) -> Value {
    shop.get(&format!("/products/{id}/values?{query}")).await
}

async fn name(shop: &Shop, id: i64, query: &str) -> String {
    text(&read(shop, id, query).await["name"]["value"])
}

async fn sofa(shop: &Shop) -> i64 {
    let mut sofa = book("SOFA");
    sofa["name"] = json!("Sofa");
    sofa["description"] = json!("For three");
    shop.create(sofa).await.unwrap().id
}

#[sqlx::test]
async fn a_name_differs_by_market_and_channel(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    let names = async || {
        let mut names = Vec::new();
        for channel in ["web", "app", "ch_web"] {
            names.push(name(&shop, id, &format!("channel={channel}")).await);
        }
        assert_eq!(name(&shop, id, "").await, "Sofa");
        names
    };
    let (us, app) = (json!({"market": "1"}), json!({"channel": "app"}));
    set(&shop, id, &us, &json!({"name": " Couch "}))
        .await
        .unwrap();
    assert_eq!(names().await, ["Couch", "Couch", "Sofa"]);
    let short = json!({"name": "C", "description": "Short\ntext"});
    set(&shop, id, &app, &short).await.unwrap();
    assert_eq!(names().await, ["Couch", "C", "Sofa"]);
    assert_eq!(
        read(&shop, id, "channel=app").await["description"]["value"],
        "Short\ntext"
    );
    let saved = set(&shop, id, &app, &json!({"name": ""})).await.unwrap();
    assert!(saved.version.is_some());
    assert_eq!(names().await, ["Couch", "Couch", "Sofa"]);
    let saved = set(&shop, id, &app, &json!({"description": " "})).await;
    assert_eq!(saved.unwrap().version, None);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.special_value")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    // The product itself did not change.
    assert_eq!(shop.version(id).await, 1);
    assert_eq!(shop.read(id).await["name"], "Sofa");
    let changes = shop.changes(id).await;
    assert_eq!(changes[0], "created");
    assert_eq!(changes[1..], ["values_changed"; 4]);
}

#[sqlx::test]
async fn other_fields_follow_the_normal_values(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    let web = json!({"channel": "web"});
    // It is the same as the normal one, but it is kept.
    set(&shop, id, &web, &json!({"name": "Sofa"}))
        .await
        .unwrap();
    let new = json!({"name": "Settee", "description": "For four"});
    shop.edit(id, new).await.unwrap();
    let values = read(&shop, id, "channel=web").await;
    let place = |value: &str, channel: Value| json!({"value": value, "market": null, "channel": channel, "language": null});
    assert_eq!(values["name"], place("Sofa", json!("web")));
    assert_eq!(values["description"], place("For four", Value::Null));
}

#[sqlx::test]
async fn attributes_follow_their_rules(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    for attribute in each_kind() {
        shop.add_attribute(attribute).await.unwrap();
    }
    let width = json!({"code": "width", "name": "Width", "owner": "variant", "kind": "number"});
    shop.add_attribute(width).await.unwrap();
    let us = json!({"market": "1"});
    let wrong = json!({
        "name": "x".repeat(256), "description": "x".repeat(50_001), "attributes": {
            "choice": "steel", "nothing": "1", "number": "200", "text": "too long", "width": "1",
        },
    });
    let found = problems(set(&shop, id, &us, &wrong).await);
    let fields: Vec<_> = found.iter().map(|problem| problem.0.as_str()).collect();
    let expected = [
        "name",
        "description",
        "attributes.choice",
        "attributes.nothing",
        "attributes.number",
        "attributes.text",
        "attributes.width",
    ];
    assert_eq!(fields, expected);
    assert_eq!(shop.changes(id).await, ["created"]);

    let normal = json!({"number": "1", "choice": "wool", "text": "all"});
    shop.edit(id, json!({"attributes": normal})).await.unwrap();
    let good = json!({"number": "1.50", "choices": ["linen", "cotton"], "yes_no": true, "date": "2026-12-25"});
    set(&shop, id, &us, &json!({"attributes": good}))
        .await
        .unwrap();
    let values = read(&shop, id, "channel=web").await["attributes"].clone();
    let shown = |code: &str| {
        (
            values[code]["value"].clone(),
            values[code]["market"].clone(),
        )
    };
    assert_eq!(shown("number"), (json!("1.5"), json!("1")));
    assert_eq!(shown("yes_no"), (json!(true), json!("1")));
    assert_eq!(shown("choice"), (json!("wool"), Value::Null));
    // Only this one is taken back.
    let back = json!({"attributes": {"number": null}});
    set(&shop, id, &us, &back).await.unwrap();
    let values = read(&shop, id, "channel=web").await["attributes"].clone();
    assert_eq!(values["number"]["value"], "1");
    assert_eq!(values["date"]["value"], "2026-12-25");
}

#[sqlx::test]
async fn readers_get_their_language(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    add_languages(&shop, &["en", "fr", "de"]).await;
    let fr = json!({"language": "FR"});
    set(&shop, id, &fr, &json!({"name": "Canapé"}))
        .await
        .unwrap();
    for channel in ["", "channel=web&", "channel=ch_web&"] {
        for (language, expected) in [("fr", "Canapé"), ("de", "Sofa"), ("en", "Sofa")] {
            let query = format!("{channel}language={language}");
            assert_eq!(name(&shop, id, &query).await, expected, "{query}");
        }
    }
    // The language is worth more than the place.
    let ch = json!({"market": "2", "language": "en"});
    set(&shop, id, &ch, &json!({"name": "Swiss sofa"}))
        .await
        .unwrap();
    assert_eq!(
        name(&shop, id, "channel=ch_web&language=fr").await,
        "Canapé"
    );
    assert_eq!(
        name(&shop, id, "channel=ch_web&language=de").await,
        "Swiss sofa"
    );
    let values = read(&shop, id, "channel=ch_web&language=fr").await;
    let expected = json!({
        "id": id.to_string(),
        "name": {"value": "Canapé", "market": null, "channel": null, "language": "fr"},
        "description": {"value": "For three", "market": null, "channel": null, "language": "en"},
        "attributes": {}, "options": [], "labels": {}, "images": {"version": "1", "items": []},
    });
    assert_eq!(values, expected);
}

#[sqlx::test]
async fn only_texts_have_a_language(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    add_languages(&shop, &["en", "fr"]).await;
    let mut all = json!({});
    for attribute in each_kind() {
        all[text(&attribute["code"])] = json!("1");
        shop.add_attribute(attribute).await.unwrap();
    }
    let fr = json!({"market": "1", "language": "fr"});
    let refused = problems(set(&shop, id, &fr, &json!({"attributes": all})).await);
    let expected = ["choice", "choices", "date", "number", "yes_no"]
        .map(|code| field(&format!("attributes.{code}"), "invalid"));
    assert_eq!(refused, expected);
    let texts = json!({"attributes": {"text": "Lin"}});
    set(&shop, id, &fr, &texts).await.unwrap();
    // The main language is allowed, because such a value counts for all languages.
    let en = json!({"market": "1", "language": "en"});
    let number = json!({"attributes": {"number": "2"}});
    set(&shop, id, &en, &number).await.unwrap();
    let values = read(&shop, id, "channel=web&language=fr").await["attributes"].clone();
    let expected = json!({
        "text": {"value": "Lin", "market": "1", "channel": null, "language": "fr"},
        "number": {"value": "2", "market": "1", "channel": null, "language": null},
    });
    assert_eq!(values, expected);
}

/// SC-002. Each bit of the number of the product says whether a step has a value.
#[sqlx::test]
async fn the_first_of_six_steps_counts(db: PgPool) {
    let shop = places(&db).await;
    add_languages(&shop, &["en", "fr", "de"]).await;
    let note = json!({"code": "note", "name": "Note", "owner": "product", "kind": "text"});
    shop.add_attribute(note).await.unwrap();
    let steps = [
        json!({"channel": "web", "language": "fr"}),
        json!({"market": "1", "language": "fr"}),
        json!({"language": "fr"}),
        json!({"channel": "web"}),
        json!({"market": "1"}),
    ];
    let others = [
        json!({"channel": "app", "language": "fr"}),
        json!({"market": "2"}),
        json!({"channel": "web", "language": "de"}),
        json!({"language": "de"}),
    ];
    for mask in 0..64_usize {
        let has = |step: usize| mask & (1 << step) != 0;
        let mut product = book(&format!("P{mask}"));
        product["name"] = json!("5");
        if has(5) {
            product["attributes"] = json!({"note": "5"});
        }
        let id = shop.create(product).await.unwrap().id;
        shop.set_state(id, "active").await.unwrap();
        // The last step first, so that the order of saving does not help.
        for (n, step) in steps.iter().enumerate().rev().filter(|(n, _)| has(*n)) {
            let values = json!({"name": n.to_string(), "attributes": {"note": n.to_string()}});
            set(&shop, id, step, &values).await.unwrap();
        }
        for other in &others {
            let wrong = json!({"name": "wrong", "attributes": {"note": "wrong"}});
            set(&shop, id, other, &wrong).await.unwrap();
        }
        for (query, possible) in [
            ("channel=web&language=fr", vec![0, 1, 2, 3, 4, 5]),
            ("channel=web", vec![3, 4, 5]),
            ("language=fr", vec![2, 5]),
            ("", vec![5]),
        ] {
            let first = possible.iter().copied().find(|step| has(*step));
            let values = read(&shop, id, query).await;
            let expected = first.map_or(Value::Null, |step| json!(step.to_string()));
            assert_eq!(
                values["attributes"]["note"]["value"], expected,
                "{mask} {query}"
            );
            let expected = first.unwrap_or(5);
            assert_eq!(
                values["name"]["value"],
                expected.to_string(),
                "{mask} {query}"
            );
            if expected < 5 {
                let mut place = json!({"market": null, "channel": null, "language": "en"});
                for (field, value) in steps[expected].as_object().unwrap() {
                    place[field] = value.clone();
                }
                place["value"] = json!(expected.to_string());
                assert_eq!(values["name"], place, "{mask} {query}");
                assert_eq!(values["attributes"]["note"], place, "{mask} {query}");
            }
        }
    }
    // The list of a channel says the same as each product.
    for (list, query) in [
        ("?limit=100", ""),
        ("?limit=100&language=fr", "&language=fr"),
    ] {
        let page = shop.get(&format!("/channels/web/products{list}")).await;
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 64);
        for item in items {
            let id = support::number(&item["id"]);
            let expected = name(&shop, id, &format!("channel=web{query}")).await;
            assert_eq!(item["name"], expected);
        }
    }
}

#[sqlx::test]
async fn a_wrong_place_is_refused(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await.to_string();
    let save = |mut json: Value| {
        json["id"] = json!(id);
        json["name"] = json!("x");
        shop.run::<SetSpecialValues>(json)
    };
    assert_eq!(
        problems(save(json!({})).await),
        [field("language", "required")]
    );
    // The shop has no languages.
    let fr = json!({"market": "1", "language": "fr"});
    assert_eq!(problems(save(fr).await), [field("language", "unknown")]);
    add_languages(&shop, &["en"]).await;
    let en = save(json!({"language": "en"})).await;
    assert_eq!(problems(en), [field("language", "required")]);
    let wrong = json!({"market": "9", "channel": "8", "language": "fr"});
    let expected = [
        field("market", "invalid"),
        field("market", "unknown"),
        field("channel", "unknown"),
        field("language", "unknown"),
    ];
    assert_eq!(problems(save(wrong).await), expected);
    // The values are checked too.
    let json = json!({"id": id, "market": "9", "name": "x".repeat(256)});
    let expected = [field("market", "unknown"), field("name", "too_long")];
    let refused = shop.run::<SetSpecialValues>(json).await;
    assert_eq!(problems(refused), expected);
    let json = json!({"id": "99", "market": "1", "name": "x"});
    let missing = shop.run::<SetSpecialValues>(json).await.unwrap_err();
    assert_eq!(missing.kind(), "not_found");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.special_value")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test]
async fn a_second_change_must_read_again(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await.to_string();
    let save = |version: Option<&str>, name: &str| {
        let json = json!({"id": id, "market": "1", "version": version, "name": name});
        shop.run::<SetSpecialValues>(json)
    };
    let number = |saved: Saved| json!(saved.unwrap().version.unwrap()).to_string();
    let refused = |saved: Saved| assert_eq!(saved.unwrap_err().kind(), "conflict");
    refused(save(Some("1"), "A").await);
    let first = number(save(None, "A").await);
    refused(save(None, "B").await);
    let second = number(save(Some(&first), "B").await);
    refused(save(Some(&first), "C").await);
    // The same again changes nothing.
    assert_eq!(number(save(Some(&second), "B").await), second);
    assert_eq!(shop.changes(1).await.len(), 3);
    // Taken back and saved again: no old version fits.
    save(Some(&second), "").await.unwrap();
    refused(save(Some(&second), "C").await);
    // Taking back nothing is fine.
    assert_eq!(save(None, "").await.unwrap().version, None);
    let third = number(save(None, "C").await);
    for old in [&first, &second] {
        assert_ne!(*old, third);
        refused(save(Some(old), "D").await);
    }
}

#[sqlx::test]
async fn staff_and_a_translator_do_not_stop_each_other(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    add_languages(&shop, &["en", "fr"]).await;
    let id = id.to_string();
    let edit = json!({"id": id, "version": "1", "description": "New"});
    // Both have read version 1 of the product.
    shop.run::<catalog::api::EditProduct>(edit).await.unwrap();
    let fr = json!({"id": id, "language": "fr", "name": "Canapé"});
    shop.run::<SetSpecialValues>(fr).await.unwrap();
    let edit = json!({"id": id, "version": "2", "description": "Newer"});
    shop.run::<catalog::api::EditProduct>(edit).await.unwrap();
    let here = json!({"id": id, "market": "1", "language": "fr", "name": "Sofa US"});
    shop.run::<SetSpecialValues>(here).await.unwrap();
}

#[sqlx::test]
async fn rules_count_special_values(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    let mut ids = Vec::new();
    for attribute in each_kind() {
        ids.push(shop.add_attribute(attribute).await.unwrap().id);
    }
    let (number, choice) = (ids[1], ids[4]);
    let values = json!({"attributes": {"number": "15", "choice": "wool"}});
    set(&shop, id, &json!({"channel": "ch_web"}), &values)
        .await
        .unwrap();
    // The same product, so it counts once.
    set(&shop, id, &json!({"market": "1"}), &values)
        .await
        .unwrap();
    let cotton = json!([{"code": "cotton", "name": "Cotton"}]);
    for (attribute, rule, name) in [
        (number, json!({"max": "10"}), "max"),
        (choice, json!({"choices": cotton}), "choices"),
    ] {
        let refused = shop.edit_attribute(attribute, rule).await.unwrap_err();
        let CommandError::Invalid(found) = &refused else {
            panic!("{refused:?}")
        };
        assert!(found.iter().next().unwrap().message.ends_with(": 1"));
        assert_eq!(problems::<()>(Err(refused)), [field(name, "in_use")]);
    }
    let max = json!({"max": "15"});
    shop.edit_attribute(number, max).await.unwrap();
}

#[sqlx::test]
async fn archived_attributes_hide_special_values(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    let care = shop.add_attribute(care).await.unwrap().id;
    let us = json!({"market": "1"});
    let wash = json!({"name": "Couch", "attributes": {"care": "Wash"}});
    set(&shop, id, &us, &wash).await.unwrap();
    let archive = json!({"archived": true});
    shop.edit_attribute(care, archive).await.unwrap();
    assert_eq!(
        read(&shop, id, "channel=web").await["attributes"],
        json!({})
    );
    let list = shop.get(&format!("/products/{id}/special-values")).await;
    assert_eq!(list["items"][0]["attributes"], json!({}));
    let refused = set(&shop, id, &us, &json!({"attributes": {"care": "x"}})).await;
    assert_eq!(problems(refused), [field("attributes.care", "unknown")]);
    // The hidden value is kept, although nothing else is left.
    let saved = set(&shop, id, &us, &json!({"name": ""})).await.unwrap();
    assert!(saved.version.is_some());
    let restore = json!({"archived": false});
    shop.edit_attribute(care, restore).await.unwrap();
    let values = read(&shop, id, "channel=web").await;
    assert_eq!(values["attributes"]["care"]["value"], "Wash");
}

#[sqlx::test]
async fn types_count_special_values(db: PgPool) {
    let shop = places(&db).await;
    for code in ["sole", "material"] {
        let json = json!({"code": code, "name": code, "owner": "product", "kind": "text"});
        shop.add_attribute(json).await.unwrap();
    }
    let id = sofa(&shop).await;
    let us = json!({"market": "1"});
    let sole = json!({"attributes": {"sole": "rubber"}});
    set(&shop, id, &us, &sole).await.unwrap();
    for (name, attributes) in [
        ("Shoes", ["sole", "material"].as_slice()),
        ("Hats", &["material"]),
    ] {
        let json = json!({"name": name, "attributes": attributes});
        shop.run::<AddProductType>(json).await.unwrap();
    }
    let hat = shop.edit(id, json!({"type": "2"})).await;
    assert_eq!(problems(hat), [field("type", "in_use")]);
    shop.edit(id, json!({"type": "1"})).await.unwrap();
    let less = json!({"id": "1", "version": "1", "attributes": ["material"]});
    let refused = shop.run::<EditProductType>(less.clone()).await;
    assert_eq!(problems(refused), [field("attributes", "in_use")]);

    let back = json!({"attributes": {"sole": null}});
    set(&shop, id, &us, &back).await.unwrap();
    shop.run::<EditProductType>(less).await.unwrap();
    let refused = set(&shop, id, &us, &sole).await;
    assert_eq!(problems(refused), [field("attributes.sole", "unknown")]);
    shop.edit(id, json!({"type": "2"})).await.unwrap();
}

#[sqlx::test]
async fn a_required_attribute_needs_a_normal_value(db: PgPool) {
    let shop = places(&db).await;
    let care =
        json!({"code": "care", "name": "C", "owner": "product", "kind": "text", "required": true});
    shop.add_attribute(care).await.unwrap();
    let id = sofa(&shop).await;
    let wash = json!({"attributes": {"care": "Wash"}});
    set(&shop, id, &json!({"market": "1"}), &wash)
        .await
        .unwrap();
    let refused = shop.set_state(id, "active").await;
    assert_eq!(problems(refused), [field("attributes.care", "required")]);
    shop.edit(id, wash).await.unwrap();
    shop.set_state(id, "active").await.unwrap();
    // The active product still has the normal value.
    let back = json!({"attributes": {"care": null}});
    set(&shop, id, &json!({"market": "1"}), &back)
        .await
        .unwrap();
}

#[sqlx::test]
async fn closed_places_and_archived_products(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    let web = json!({"channel": "web"});
    set(&shop, id, &web, &json!({"name": "Early"}))
        .await
        .unwrap();
    let open = json!({"channel": "web", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
    assert_eq!(name(&shop, id, "channel=web").await, "Early");

    shop.set_state(id, "archived").await.unwrap();
    let refused = set(&shop, id, &web, &json!({"name": "Late"})).await;
    assert_eq!(refused.unwrap_err().kind(), "conflict");
    assert_eq!(name(&shop, id, "channel=web").await, "Early");
}

#[sqlx::test]
async fn all_special_values_are_listed(db: PgPool) {
    let shop = places(&db).await;
    let id = sofa(&shop).await;
    add_languages(&shop, &["en", "fr"]).await;
    let other = shop.create(book("OTHER")).await.unwrap().id;
    let values = |n: &str| json!({"name": n});
    for (n, place) in [
        json!({"language": "fr"}),
        json!({"market": "1"}),
        json!({"market": "1", "language": "fr"}),
        json!({"channel": "ch_web"}),
    ]
    .iter()
    .enumerate()
    {
        set(&shop, id, place, &values(&n.to_string()))
            .await
            .unwrap();
        set(&shop, other, place, &values("other")).await.unwrap();
    }
    let address = format!("/products/{id}/special-values");
    let names = async |query: &str| -> Vec<String> {
        let page = shop.get(&format!("{address}?{query}")).await;
        let items = page["items"].as_array().unwrap().iter();
        items.map(|item| text(&item["name"])).collect()
    };
    assert_eq!(names("").await, ["0", "1", "2", "3"]);
    assert_eq!(names("language=fr").await, ["0", "2"]);
    assert_eq!(names("language=en").await, ["1", "3"]);
    assert_eq!(names("market=1").await, ["1", "2"]);
    assert_eq!(names("channel=ch_web").await, ["3"]);
    assert_eq!(names("market=1&language=en").await, ["1"]);
    let page = shop.get(&format!("{address}?limit=3")).await;
    let next = text(&page["next"]);
    assert_eq!(names(&format!("after={next}")).await, ["3"]);
    let mut first = page["items"][1].clone();
    first["version"].take();
    let expected = json!({
        "market": "1", "channel": null, "language": "en", "version": null, "name": "1",
        "description": null, "attributes": {},
    });
    assert_eq!(first, expected);
}

#[sqlx::test]
async fn products_without_a_name_in_a_language(db: PgPool) {
    let shop = places(&db).await;
    add_languages(&shop, &["en", "fr", "de"]).await;
    let mut ids = Vec::new();
    for name in ["A", "B", "C", "D", "Old"] {
        let mut product = book(name);
        product["name"] = json!(name);
        ids.push(shop.create(product).await.unwrap().id);
    }
    shop.set_state(ids[4], "archived").await.unwrap();
    shop.set_state(ids[2], "active").await.unwrap();
    let fr = json!({"language": "fr"});
    set(&shop, ids[0], &fr, &json!({"name": "x"}))
        .await
        .unwrap();
    // These two do not have a name for everywhere.
    let only = json!({"description": "x"});
    set(&shop, ids[1], &fr, &only).await.unwrap();
    let us = json!({"market": "1", "language": "fr"});
    set(&shop, ids[2], &us, &json!({"name": "x"}))
        .await
        .unwrap();
    assert_eq!(shop.list("without_name_in=fr").await, ["B", "C", "D"]);
    assert_eq!(shop.list("without_name_in=de").await, ["A", "B", "C", "D"]);
    assert_eq!(shop.list("without_name_in=fr&state=active").await, ["C"]);
    assert_eq!(
        shop.list("without_name_in=fr&state=archived").await,
        ["Old"]
    );
    let page = shop.get("/products?without_name_in=fr&limit=2").await;
    let next = format!("without_name_in=fr&after={}", text(&page["next"]));
    assert_eq!(shop.list(&next).await, ["D"]);
}
