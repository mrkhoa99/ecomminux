//! What staff can do with products. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{EditProduct, SetProductState};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{book, number, problems, shop, t_shirt, text};

/// One problem.
fn one(field: &str, code: &'static str) -> Vec<(String, &'static str)> {
    vec![(field.to_owned(), code)]
}

fn skus(product: &Value) -> Vec<String> {
    let variants = product["variants"].as_array().unwrap().iter();
    variants.map(|variant| text(&variant["sku"])).collect()
}

/// The options as an edit needs them.
fn options(product: &Value) -> Value {
    product["options"].clone()
}

#[sqlx::test]
async fn a_product_is_created_with_its_variants(db: PgPool) {
    let shop = shop(&db).await;
    let mut shirt = t_shirt("TS");
    shirt["name"] = json!("  T-shirt ");
    shirt["options"][0]["values"] = json!(["S", "M", "L"]);
    for colour in ["Blue", "Red"] {
        let values = json!({"size": " l", "COLOUR": colour});
        let variant =
            json!({"sku": format!(" TS-L-{colour} "), "values": values, "barcode": " 12 "});
        shirt["variants"].as_array_mut().unwrap().push(variant);
    }
    let id = shop.create(shirt).await.unwrap().id;
    let product = shop.read(id).await;
    assert_eq!(product["name"], "T-shirt");
    assert_eq!(product["description"], "Soft cotton");
    assert_eq!(product["state"], "draft");
    assert_eq!(product["version"], "1");
    let names: Vec<_> = [0, 1].map(|n| text(&product["options"][n]["name"])).into();
    assert_eq!(names, ["Size", "Colour"]);
    let sizes = product["options"][0]["values"].as_array().unwrap();
    let sizes: Vec<_> = sizes.iter().map(|size| text(&size["value"])).collect();
    assert_eq!(sizes, ["S", "M", "L"]);
    let expected = [
        "ts-s-blue",
        "ts-s-red",
        "ts-m-blue",
        "ts-m-red",
        "TS-L-Blue",
        "TS-L-Red",
    ];
    assert_eq!(skus(&product), expected);
    let last = &product["variants"][5];
    assert_eq!(last["values"], json!({"Size": "L", "Colour": "Red"}));
    assert_eq!(last["barcode"], "12");
    assert_eq!(last["delivery"], "shipped");
    assert_eq!(last["for_sale"], false);
    assert_eq!(product["variants"][0]["barcode"], Value::Null);
    assert_eq!(shop.changes(id).await, ["created"]);
}

#[sqlx::test]
async fn a_book_has_one_variant_and_a_course_has_two_delivery_kinds(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("B-1")).await.unwrap().id;
    let product = shop.read(id).await;
    assert_eq!(skus(&product), ["B-1"]);
    assert_eq!(product["variants"][0]["values"], json!({}));
    let course = json!({
        "name": "Course",
        "options": [{"name": "Form", "values": ["Book", "Lesson"]}],
        "variants": [
            {"sku": "C-1", "values": {"Form": "Book"}},
            {"sku": "C-2", "values": {"Form": "Lesson"}, "delivery": "virtual"},
        ],
    });
    let id = shop.create(course).await.unwrap().id;
    let product = shop.read(id).await;
    let kinds = [0, 1].map(|n| text(&product["variants"][n]["delivery"]));
    assert_eq!(kinds, ["shipped", "virtual"]);
}

#[sqlx::test]
async fn all_problems_of_a_product_are_named_together(db: PgPool) {
    let shop = shop(&db).await;
    shop.create(book("ts-s-red")).await.unwrap();
    let mut shirt = t_shirt("TS");
    shirt["name"] = json!(" ");
    shirt["variants"][3]["values"] = json!({"Size": "M", "Colour": "Blue"});
    let expected = [
        ("name".to_owned(), "required"),
        ("variants[3].values".to_owned(), "repeated"),
        ("variants[1].sku".to_owned(), "taken"),
    ];
    assert_eq!(problems(shop.create(shirt).await), expected);
    assert_eq!(shop.list("").await, ["Book"]);
}

#[sqlx::test]
async fn every_wrong_field_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let long = |n: usize| "x".repeat(n);
    type Break = Box<dyn Fn(&mut Value)>;
    let set = |place: &'static str, value: Value| -> Break {
        Box::new(move |product| *product.pointer_mut(place).unwrap() = value.clone())
    };
    let values = |n: usize| (0..n).map(|n| n.to_string()).collect::<Vec<_>>();
    let cases: Vec<(Break, &str, &'static str)> = vec![
        (set("/name", json!(long(256))), "name", "too_long"),
        (set("/name", json!("a\u{7}")), "name", "invalid"),
        (
            set("/description", json!(long(50_001))),
            "description",
            "too_long",
        ),
        (set("/variants", json!([])), "variants", "required"),
        (
            set("/variants/0/sku", json!(" ")),
            "variants[0].sku",
            "required",
        ),
        (
            set("/variants/0/sku", json!(long(101))),
            "variants[0].sku",
            "too_long",
        ),
        (
            set("/variants/0/sku", json!("a\nb")),
            "variants[0].sku",
            "invalid",
        ),
        (
            set("/variants/1/sku", json!(" TS-S-Blue")),
            "variants[1].sku",
            "repeated",
        ),
        (
            set("/variants/0/values", json!({"Size": "S"})),
            "variants[0].values.Colour",
            "required",
        ),
        (
            set("/variants/0/values", json!({"Size": "XL", "Colour": "Red"})),
            "variants[0].values.Size",
            "unknown",
        ),
        (
            set("/variants/0/values/Fit", json!("Slim")),
            "variants[0].values.Fit",
            "unknown",
        ),
        (
            set("/variants/0/delivery", json!("pigeon")),
            "variants[0].delivery",
            "unknown",
        ),
        (
            set("/variants/0/barcode", json!(long(101))),
            "variants[0].barcode",
            "too_long",
        ),
        (
            set("/options/1/name", json!("SIZE")),
            "options[1].name",
            "repeated",
        ),
        (
            set("/options/1/name", json!("")),
            "options[1].name",
            "required",
        ),
        (
            set("/options/1/values/1", json!("blue")),
            "options[1].values[1]",
            "repeated",
        ),
        (
            set("/options/1/values/1", json!(long(101))),
            "options[1].values[1]",
            "too_long",
        ),
        (
            set("/options/1/values", json!([])),
            "options[1].values",
            "required",
        ),
        (
            set("/options/1/values", json!(values(201))),
            "options[1].values",
            "too_many",
        ),
    ];
    for (break_it, field, code) in cases {
        let mut shirt = t_shirt("TS");
        if field.ends_with("Fit") {
            shirt["variants"][0]["values"]["Fit"] = json!("");
        }
        if field.starts_with("variants[0]") {
            shirt["variants"][0]["delivery"] = json!("shipped");
            shirt["variants"][0]["barcode"] = json!("");
        }
        break_it(&mut shirt);
        let found = problems(shop.create(shirt).await);
        assert_eq!(found[0], (field.to_owned(), code), "{found:?}");
        // A wrong list of options makes the variants wrong too.
        assert!(
            found.len() == 1 || field.starts_with("options"),
            "{found:?}"
        );
    }
    let option = |n: usize| json!({"name": format!("O{n}"), "values": ["1"]});
    let mut many = book("B");
    many["options"] = (0..6).map(option).collect();
    assert_eq!(
        problems(shop.create(many).await),
        one("options", "too_many")
    );
    let mut many = book("B");
    many["variants"] = (0..1001).map(|n| json!({"sku": n.to_string()})).collect();
    assert_eq!(
        problems(shop.create(many).await),
        one("variants", "too_many")
    );
    let mut many = book("B");
    many["variants"] = (0..50)
        .map(|n| json!({"sku": n.to_string(), "delivery": "x"}))
        .collect();
    assert_eq!(problems(shop.create(many).await).len(), 20);
    assert!(shop.list("").await.is_empty());
}

#[sqlx::test]
async fn the_largest_product_works(db: PgPool) {
    let shop = shop(&db).await;
    let options: Vec<_> = (0..5)
        .map(|o| json!({"name": format!("O{o}"), "values": (0..200).map(|v| v.to_string()).collect::<Vec<_>>()}))
        .collect();
    let variant = |n: usize| {
        let value = |o: usize| {
            (
                format!("O{o}"),
                json!((n / 200_usize.pow(o as u32) % 200).to_string()),
            )
        };
        json!({"sku": format!("SKU-{n}"), "values": (0..5).map(value).collect::<serde_json::Map<_, _>>()})
    };
    let variants: Vec<_> = (0..1000).map(variant).collect();
    let large = json!({"name": "Large", "options": options, "variants": variants});
    let id = shop.create(large).await.unwrap().id;
    let product = shop.read(id).await;
    assert_eq!(product["variants"].as_array().unwrap().len(), 1000);
    assert_eq!(product["variants"][999]["values"]["O0"], "199");
    let more = json!({"variants": [{"sku": "more", "values": {"O0": "7"}}]});
    assert_eq!(
        problems(shop.edit(id, more).await),
        one("variants", "too_many")
    );
}

#[sqlx::test]
async fn products_are_listed_by_state_and_found_by_sku(db: PgPool) {
    let shop = shop(&db).await;
    let mut ids = Vec::new();
    for name in ["A", "B", "C", "D"] {
        let mut product = book(&format!("SKU-{name}"));
        product["name"] = json!(name);
        ids.push(shop.create(product).await.unwrap().id);
    }
    shop.set_state(ids[1], "active").await.unwrap();
    shop.set_state(ids[2], "archived").await.unwrap();
    for (query, names) in [
        ("", &["A", "B", "D"][..]),
        ("state=draft", &["A", "D"]),
        ("state=active", &["B"]),
        ("state=archived", &["C"]),
        ("sku= sku-c", &["C"]),
        ("sku=sku-c&state=draft", &[]),
        ("sku=SKU-A&state=draft", &["A"]),
        ("sku=sku", &[]),
    ] {
        assert_eq!(shop.list(query).await, names, "{query}");
    }
    let first = shop.get("/products?limit=2").await;
    let next = format!("limit=2&after={}", text(&first["next"]));
    assert_eq!(shop.list(&next).await, ["D"]);
    let drafts = shop.get("/products?limit=1&state=draft").await;
    let next = format!("limit=1&state=draft&after={}", text(&drafts["next"]));
    assert_eq!(shop.list(&next).await, ["D"]);
}

#[sqlx::test]
async fn an_edit_changes_only_what_is_given(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let before = shop.read(id).await;
    let saved = shop.edit(id, json!({"name": "Shirt"})).await.unwrap();
    assert_eq!((saved.id, saved.version.number()), (id, 2));
    let mut expected = before.clone();
    expected["name"] = json!("Shirt");
    expected["version"] = json!("2");
    assert_eq!(shop.read(id).await, expected);

    let variant = &before["variants"][2]["id"];
    let change = json!({"id": variant, "sku": "New", "barcode": "4", "delivery": "virtual"});
    let edit = json!({"description": "", "variants": [change]});
    shop.edit(id, edit).await.unwrap();
    expected["version"] = json!("3");
    expected["description"] = json!("");
    for (field, value) in [("sku", "New"), ("barcode", "4"), ("delivery", "virtual")] {
        expected["variants"][2][field] = json!(value);
    }
    assert_eq!(shop.read(id).await, expected);
    let edit = json!({"variants": [{"id": variant, "barcode": ""}]});
    shop.edit(id, edit).await.unwrap();
    assert_eq!(shop.read(id).await["variants"][2]["barcode"], Value::Null);
    assert_eq!(
        shop.changes(id).await,
        ["created", "edited", "edited", "edited"]
    );

    // Nothing is different, so nothing is saved.
    let edit =
        json!({"name": "Shirt ", "options": options(&before), "variants": [{"id": variant}]});
    assert_eq!(shop.edit(id, edit).await.unwrap().version.number(), 4);
    assert_eq!(shop.changes(id).await.len(), 4);
    let missing = shop.edit(999, json!({"name": "x"})).await.unwrap_err();
    assert_eq!(missing.kind(), "not_found");
}

#[sqlx::test]
async fn the_second_of_two_edits_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("B")).await.unwrap().id.to_string();
    for (name, result) in [("First", "saved"), ("Second", "conflict")] {
        let edit = json!({"id": id, "version": "1", "name": name});
        let saved = shop.run::<EditProduct>(edit).await;
        assert_eq!(saved.map_or_else(|error| error.kind(), |_| "saved"), result);
    }
    let state = json!({"id": id, "version": "1", "state": "active"});
    let saved = shop.run::<SetProductState>(state).await;
    assert_eq!(saved.unwrap_err().kind(), "conflict");
    assert_eq!(shop.list("state=draft").await, ["First"]);
}

#[sqlx::test]
async fn a_new_size_keeps_the_other_variants(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let before = shop.read(id).await;
    let mut edit = json!({
        "options": options(&before),
        "variants": [{"sku": "ts-l", "values": {"Size": "L", "Color": "Red"}}],
    });
    // It comes first, and a size and an option get new names.
    let sizes = edit["options"][0]["values"].as_array_mut().unwrap();
    sizes[1]["value"] = json!("Medium");
    sizes.insert(0, json!({"value": "L"}));
    edit["options"][1]["name"] = json!("Color");
    edit["options"].as_array_mut().unwrap().swap(0, 1);
    shop.edit(id, edit).await.unwrap();
    let after = shop.read(id).await;
    assert_eq!(after["options"][0]["name"], "Color");
    assert_eq!(after["options"][1]["values"][0]["value"], "L");
    assert_eq!(after["options"][1]["id"], before["options"][0]["id"]);
    assert_eq!(after["variants"].as_array().unwrap().len(), 5);
    for n in 0..4 {
        assert_eq!(after["variants"][n]["id"], before["variants"][n]["id"]);
        assert_eq!(after["variants"][n]["sku"], before["variants"][n]["sku"]);
    }
    let values = json!({"Size": "Medium", "Color": "Red"});
    assert_eq!(after["variants"][3]["values"], values);
    let values = json!({"Size": "L", "Color": "Red"});
    assert_eq!(after["variants"][4]["values"], values);
}

#[sqlx::test]
async fn options_can_be_added_and_removed_only_with_the_variants(db: PgPool) {
    let shop = shop(&db).await;
    let mut shirt = t_shirt("TS");
    shirt["options"][0]["values"] = json!(["S", "M", "Unused"]);
    let id = shop.create(shirt).await.unwrap().id;
    let last = shop.read(id).await["variants"][3]["id"].clone();
    let archive = json!({"variants": [{"id": last, "archived": true}]});
    shop.edit(id, archive).await.unwrap();
    let product = shop.read(id).await;
    let ids: Vec<_> = (0..4)
        .map(|n| product["variants"][n]["id"].clone())
        .collect();

    // A new option.
    let mut with_fit = options(&product);
    with_fit
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "Fit", "values": [{"value": "Slim"}, {"value": "Wide"}]}));
    let edit = json!({"options": with_fit, "name": ""});
    let expected = [
        ("name".to_owned(), "required"),
        ("variants".to_owned(), "required"),
    ];
    assert_eq!(problems(shop.edit(id, edit).await), expected);
    let slim = |ids: &[Value]| -> Value {
        ids.iter()
            .map(|id| json!({"id": id, "values": {"Fit": "Slim"}}))
            .collect()
    };
    // The archived variant counts too.
    let edit = json!({"options": with_fit, "variants": slim(&ids[..3])});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("variants", "required")
    );
    let edit = json!({"options": with_fit, "variants": slim(&ids)});
    shop.edit(id, edit).await.unwrap();
    let product = shop.read(id).await;
    let values = json!({"Size": "M", "Colour": "Red", "Fit": "Slim"});
    assert_eq!(product["variants"][3]["values"], values);

    // A value that no variant uses can go, but not one that only an archived variant uses.
    let mut fewer = options(&product);
    let sizes = fewer[0]["values"].as_array_mut().unwrap();
    assert_eq!(sizes.pop().unwrap()["value"], "Unused");
    shop.edit(id, json!({"options": fewer})).await.unwrap();
    let to_blue = json!({"id": ids[1], "values": {"Colour": "Blue"}, "sku": "x"});
    fewer[1]["values"].as_array_mut().unwrap().pop();
    let edit = json!({"options": fewer, "variants": [to_blue]});
    let found = problems(shop.edit(id, edit).await);
    assert!(
        found.contains(&("options".to_owned(), "in_use")),
        "{found:?}"
    );

    // An option can go if each variant gives it up.
    let mut without_fit = options(&shop.read(id).await);
    without_fit.as_array_mut().unwrap().pop();
    let edit = json!({"options": without_fit});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("options", "in_use")
    );
    let give_up = |name: &str| -> Value {
        ids.iter()
            .map(|id| json!({"id": id, "values": {name: null}}))
            .collect()
    };
    let edit = json!({"options": without_fit, "variants": give_up("fit")});
    shop.edit(id, edit).await.unwrap();
    assert_eq!(shop.read(id).await["options"].as_array().unwrap().len(), 2);
    // The remaining values must still be different.
    let only_size = json!([without_fit[0]]);
    let edit = json!({"options": only_size, "variants": give_up("Colour")});
    let found = problems(shop.edit(id, edit).await);
    let expected = [1, 3].map(|n| (format!("variants[{n}].values"), "repeated"));
    assert_eq!(found, expected);
    let found = problems(shop.edit(id, json!({"variants": give_up("Size")})).await);
    assert_eq!(found[0], ("variants[0].values.Size".to_owned(), "required"));
}

#[sqlx::test]
async fn ids_of_an_edit_must_belong_to_the_product(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let other = shop.create(t_shirt("OT")).await.unwrap().id;
    let (product, other) = (shop.read(id).await, shop.read(other).await);
    let own = &product["variants"][0]["id"];
    let edit = json!({"variants": [{"id": other["variants"][0]["id"], "sku": "x"}]});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("variants[0].id", "unknown")
    );
    let edit = json!({"variants": [{"id": own}, {"id": own}]});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("variants[1].id", "repeated")
    );
    // Not even one that a client makes up for a new one.
    let edit = json!({"variants": [{"id": "-1", "sku": "x"}]});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("variants[0].id", "unknown")
    );
    let edit = json!({"variants": [{"values": {"Size": "S", "Colour": "Red"}}]});
    assert!(problems(shop.edit(id, edit).await).contains(&("variants[0].sku".into(), "required")));
    for (place, field) in [
        ("/0/id", "options[0].id"),
        ("/0/values/0/id", "options[0].values[0].id"),
    ] {
        let mut options = options(&product);
        *options.pointer_mut(place).unwrap() = other["options"].pointer(place).unwrap().clone();
        let found = problems(shop.edit(id, json!({"options": options})).await);
        assert_eq!(found[0], (field.to_owned(), "unknown"));
    }
    // A value of another option of the same product.
    let mut moved = options(&product);
    moved[0]["values"][0]["id"] = product["options"][1]["values"][0]["id"].clone();
    let found = problems(shop.edit(id, json!({"options": moved})).await);
    assert_eq!(found[0], ("options[0].values[0].id".to_owned(), "unknown"));
    let mut twice = options(&product);
    twice[1] = twice[0].clone();
    twice[1]["name"] = json!("Other");
    let found = problems(shop.edit(id, json!({"options": twice})).await);
    assert_eq!(found[0], ("options[1].id".to_owned(), "repeated"));
    let mut wrong = options(&product);
    wrong[0]["values"][1]["value"] = json!("s");
    let found = problems(shop.edit(id, json!({"options": wrong})).await);
    assert_eq!(
        found[0],
        ("options[0].values[1].value".to_owned(), "repeated")
    );
}

#[sqlx::test]
async fn a_sku_belongs_to_one_variant_for_ever(db: PgPool) {
    let shop = shop(&db).await;
    let old = shop.create(book("OLD")).await.unwrap().id;
    shop.set_state(old, "archived").await.unwrap();
    let taken = one("variants[0].sku", "taken");
    assert_eq!(problems(shop.create(book(" old ")).await), taken);
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let product = shop.read(id).await;
    let [a, b] = [0, 1].map(|n| product["variants"][n]["id"].clone());
    let edit = json!({"variants": [{"id": a, "sku": "Old"}]});
    assert_eq!(problems(shop.edit(id, edit).await), taken);
    // Already used by a variant that this edit does not name.
    let edit = json!({"variants": [{"id": b, "sku": "TS-S-Blue"}]});
    assert_eq!(
        problems(shop.edit(id, edit).await),
        one("variants[0].sku", "repeated")
    );

    // Two variants swap their SKUs and values, and a new one takes a SKU that is given up.
    let swap = json!({"variants": [
        {"id": a, "sku": "ts-s-red", "values": {"Colour": "Red"}},
        {"id": b, "sku": "ts-s-blue", "values": {"Colour": "Blue"}},
    ]});
    shop.edit(id, swap).await.unwrap();
    let after = shop.read(id).await;
    assert_eq!(skus(&after)[..2], ["ts-s-red", "ts-s-blue"]);
    assert_eq!(after["variants"][0]["values"]["Colour"], "Red");
    let mut options = options(&after);
    options[0]["values"]
        .as_array_mut()
        .unwrap()
        .push(json!({"value": "L"}));
    let edit = json!({"options": options, "variants": [
        {"sku": "ts-s-red", "values": {"Size": "L", "Colour": "Red"}},
        {"id": a, "sku": "TS-S-RED-2"},
    ]});
    shop.edit(id, edit).await.unwrap();
    // Other letters are allowed for the same variant.
    let edit = json!({"variants": [{"id": b, "sku": "TS-s-Blue"}]});
    shop.edit(id, edit).await.unwrap();
    let expected = [
        "TS-S-RED-2",
        "TS-s-Blue",
        "ts-m-blue",
        "ts-m-red",
        "ts-s-red",
    ];
    assert_eq!(skus(&shop.read(id).await), expected);
}

#[sqlx::test]
async fn a_product_goes_through_all_states(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let before = shop.read(id).await;
    let for_sale = async || {
        let product = shop.read(id).await;
        product["variants"][0]["for_sale"] == json!(true)
    };
    assert!(!for_sale().await);
    shop.set_state(id, "active").await.unwrap();
    assert!(for_sale().await);
    shop.set_state(id, "draft").await.unwrap();
    assert!(!for_sale().await);
    shop.set_state(id, "active").await.unwrap();
    shop.set_state(id, "archived").await.unwrap();
    assert!(!for_sale().await);
    for refused in [
        shop.edit(id, json!({"name": "x"})).await,
        shop.set_state(id, "active").await,
    ] {
        assert_eq!(refused.unwrap_err().kind(), "conflict");
    }
    // It has this state already, so an old version does not matter.
    let again = json!({"id": id.to_string(), "version": "1", "state": "archived"});
    let saved = shop.run::<SetProductState>(again).await.unwrap();
    assert_eq!(saved.version.number(), 5);
    shop.set_state(id, "draft").await.unwrap();
    let mut expected = before;
    expected["version"] = json!("6");
    assert_eq!(shop.read(id).await, expected);
    let actions = [
        "created",
        "activated",
        "made_draft",
        "activated",
        "archived",
        "restored",
    ];
    assert_eq!(shop.changes(id).await, actions);
    let missing = shop.set_state(999, "draft").await.unwrap_err();
    assert_eq!(missing.kind(), "not_found");
}

#[sqlx::test]
async fn single_variants_can_be_archived_but_not_the_last_one_on_sale(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    let product = shop.read(id).await;
    let archive = |places: &[usize], archived: bool| -> Value {
        let change = |n: &usize| json!({"id": product["variants"][*n]["id"], "archived": archived});
        json!({"variants": places.iter().map(change).collect::<Vec<_>>()})
    };
    shop.edit(id, archive(&[0, 1], true)).await.unwrap();
    let after = shop.read(id).await;
    let for_sale = [0, 1, 2, 3].map(|n| after["variants"][n]["for_sale"] == json!(true));
    assert_eq!(for_sale, [false, false, true, true]);
    let refused = shop.edit(id, archive(&[2, 3], true)).await;
    assert_eq!(problems(refused), one("variants", "required"));
    shop.edit(id, archive(&[0], false)).await.unwrap();
    assert_eq!(shop.read(id).await["variants"][0]["for_sale"], true);

    // A draft can have none, but cannot be made active then.
    shop.set_state(id, "draft").await.unwrap();
    shop.edit(id, archive(&[0, 2, 3], true)).await.unwrap();
    let refused = shop.set_state(id, "active").await.unwrap_err();
    assert_eq!(refused.kind(), "conflict");
    assert!(number(&product["variants"][0]["id"]) > 0);
}
