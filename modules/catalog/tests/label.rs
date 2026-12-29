//! Translations of categories, attributes and options. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddCategory, AddLanguage, DeleteCategory, EditCategory, EditLanguage, MoveCategory,
    RemoveLanguage, SavedTranslation, SavedWords, TranslateAttribute, TranslateCategory,
    TranslateWords,
};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, problems, shop, t_shirt, text};

/// A shop in English, French and German.
async fn start(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    for code in ["en", "fr", "de"] {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
    shop
}

async fn category(shop: &Shop, name: &str, description: &str) -> i64 {
    let json = json!({"name": name, "description": description});
    shop.run::<AddCategory>(json).await.unwrap().id
}

/// An attribute with the choices leather and wool.
async fn material(shop: &Shop, owner: &str) -> i64 {
    let choices = json!([{"code": "leather", "name": "Leather"}, {"code": "wool", "name": "Wool"}]);
    let json = json!({
        "code": "material", "name": "Material", "owner": owner, "kind": "choices",
        "choices": choices,
    });
    shop.add_attribute(json).await.unwrap().id
}

/// `list` is `categories` or `attributes`. Gives the version of the French or other translation.
async fn version(shop: &Shop, list: &str, id: i64, language: &str) -> Value {
    let page = shop.get(&format!("/{list}/{id}/translations")).await;
    let items = page["items"].as_array().unwrap().iter();
    let mut own = items.filter(|item| item["language"] == language);
    own.next()
        .map_or(Value::Null, |item| item["version"].clone())
}

type Saved = Result<SavedTranslation, CommandError>;

/// Changes the newest version.
async fn set_category(shop: &Shop, id: i64, language: &str, mut json: Value) -> Saved {
    json["version"] = version(shop, "categories", id, language).await;
    json["id"] = json!(id.to_string());
    json["language"] = json!(language);
    shop.run::<TranslateCategory>(json).await
}

/// Changes the newest version.
async fn set_attribute(shop: &Shop, id: i64, language: &str, mut json: Value) -> Saved {
    json["version"] = version(shop, "attributes", id, language).await;
    json["id"] = json!(id.to_string());
    json["language"] = json!(language);
    shop.run::<TranslateAttribute>(json).await
}

async fn set_words(shop: &Shop, language: &str, words: Value) -> Result<SavedWords, CommandError> {
    let json = json!({"language": language, "words": words});
    shop.run::<TranslateWords>(json).await
}

fn word(option: &str, value: Option<&str>, text: &str) -> Value {
    json!({"option": option, "value": value, "text": text})
}

/// The options of a product as a reader sees them: `Size: S, M`.
async fn options(shop: &Shop, id: i64, language: &str) -> Vec<String> {
    let product = shop
        .get(&format!("/products/{id}/values?language={language}"))
        .await;
    let show = |option: &Value| {
        let values = option["values"].as_array().unwrap().iter();
        let values: Vec<_> = values.map(|value| text(&value["value"])).collect();
        format!("{}: {}", text(&option["name"]), values.join(", "))
    };
    let options = product["options"].as_array().unwrap();
    options.iter().map(show).collect()
}

/// All labels without a translation, in pages of this size.
async fn untranslated(shop: &Shop, language: &str, limit: u32) -> Vec<Value> {
    let address = format!("/untranslated-labels?language={language}&limit={limit}");
    let (mut all, mut after) = (Vec::new(), String::new());
    loop {
        let page = shop.get(&format!("{address}{after}")).await;
        all.extend(page["items"].as_array().unwrap().iter().cloned());
        if page["next"].is_null() {
            return all;
        }
        after = format!("&after={}", text(&page["next"]));
    }
}

async fn count(db: &PgPool, table: &'static str) -> i64 {
    let sql = match table {
        "category" => "SELECT count(*) FROM catalog.category_label",
        "attribute" => "SELECT count(*) FROM catalog.attribute_label",
        _ => "SELECT count(*) FROM catalog.word",
    };
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn a_category_is_translated(db: PgPool) {
    let shop = start(&db).await;
    let id = category(&shop, "Shoes", "For all").await;
    let hats = category(&shop, "Hats", "").await;
    let product = shop.create(book("B")).await.unwrap().id;
    let place = json!({"id": id.to_string(), "put": [product.to_string()]});
    shop.run::<catalog::api::PlaceProducts>(place)
        .await
        .unwrap();
    let new = json!({"name": " Chaussures ", "description": "Pour\ntous"});
    let saved = set_category(&shop, id, "FR", new).await.unwrap();
    assert!(saved.version.is_some());

    for (query, name, description) in [
        ("?language=fr", "Chaussures", "Pour\ntous"),
        ("?language=de", "Shoes", "For all"),
        ("?language=en", "Shoes", "For all"),
        ("", "Shoes", "For all"),
    ] {
        let tree = shop.get(&format!("/categories{query}")).await;
        assert_eq!(tree["items"][0]["name"], name);
        assert_eq!(tree["items"][1]["name"], "Hats");
        let one = shop.get(&format!("/categories/{id}{query}")).await;
        assert_eq!(
            (&one["name"], &one["description"]),
            (&json!(name), &json!(description))
        );
        let own = shop
            .get(&format!("/products/{product}/categories{query}"))
            .await;
        assert_eq!(own["items"][0]["name"], name);
    }
    // The category itself did not change.
    let one = shop.get(&format!("/categories/{id}")).await;
    assert_eq!(one["version"], "1");
    assert_eq!(
        shop.changes_of("catalog.category", id).await,
        ["created", "products_changed", "translated"]
    );

    // Only what is sent is changed, and the translation stays if the main text changes.
    let edit = json!({"id": id.to_string(), "version": "1", "name": "Footwear"});
    shop.run::<EditCategory>(edit).await.unwrap();
    set_category(&shop, id, "fr", json!({"description": " "}))
        .await
        .unwrap();
    let one = shop.get(&format!("/categories/{id}?language=fr")).await;
    assert_eq!(
        (&one["name"], &one["description"]),
        (&json!("Chaussures"), &json!("For all"))
    );
    let list = shop.get(&format!("/categories/{id}/translations")).await;
    assert_eq!(list["items"][0]["description"], Value::Null);
    let saved = set_category(&shop, id, "fr", json!({"name": ""})).await;
    assert_eq!(saved.unwrap().version, None);
    let one = shop.get(&format!("/categories/{id}?language=fr")).await;
    assert_eq!(one["name"], "Footwear");
    assert_eq!(count(&db, "category").await, 0);
    let list = shop.get(&format!("/categories/{hats}/translations")).await;
    assert_eq!(list, json!({"items": [], "next": null}));
}

#[sqlx::test]
async fn an_attribute_is_translated_with_its_choices(db: PgPool) {
    let shop = start(&db).await;
    let id = material(&shop, "product").await;
    let weight = json!({"code": "weight", "name": "Weight", "owner": "variant", "kind": "number"});
    let weight = shop.add_attribute(weight).await.unwrap().id;
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    shop.add_attribute(care).await.unwrap();
    let mut both = book("B");
    both["attributes"] = json!({"material": ["leather", "wool"]});
    both["variants"][0]["attributes"] = json!({"weight": "2"});
    let product = shop.create(both).await.unwrap().id;
    let mut leather = book("L");
    leather["attributes"] = json!({"material": ["leather"]});
    let leather = shop.create(leather).await.unwrap().id;

    let new = json!({"name": "Matière", "choices": {"leather": " Cuir "}});
    set_attribute(&shop, id, "fr", new).await.unwrap();
    set_attribute(&shop, weight, "fr", json!({"name": "Poids"}))
        .await
        .unwrap();
    let labels = async |id: i64, query: &str| {
        let product = shop.get(&format!("/products/{id}/values?{query}")).await;
        product["labels"].clone()
    };
    let french = json!({
        "material": {"name": "Matière", "choices": {"leather": "Cuir", "wool": "Wool"}},
        "weight": {"name": "Poids", "choices": {}},
    });
    assert_eq!(labels(product, "language=fr").await, french);
    let english = json!({
        "material": {"name": "Material", "choices": {"leather": "Leather", "wool": "Wool"}},
        "weight": {"name": "Weight", "choices": {}},
    });
    for query in ["", "language=en", "language=de"] {
        assert_eq!(labels(product, query).await, english);
    }
    // Only what this product has.
    let only = json!({"material": {"name": "Matière", "choices": {"leather": "Cuir"}}});
    assert_eq!(labels(leather, "language=fr").await, only);

    for address in ["/attributes?", "/attributes?code=material&"] {
        let list = shop.get(&format!("{address}language=fr")).await;
        assert_eq!(list["items"][0]["name"], "Matière");
        assert_eq!(list["items"][0]["choices"][0]["name"], "Cuir");
        assert_eq!(list["items"][0]["choices"][0]["code"], "leather");
    }
    let one = shop.get(&format!("/attributes/{id}?language=fr")).await;
    assert_eq!(one["choices"][1]["name"], "Wool");
    assert_eq!(one["version"], "1");
    let one = shop.get(&format!("/attributes/{id}")).await;
    assert_eq!(one["name"], "Material");
    let list = shop.get(&format!("/attributes/{id}/translations")).await;
    let item = json!({
        "language": "fr", "version": list["items"][0]["version"], "name": "Matière",
        "choices": {"leather": "Cuir"},
    });
    assert_eq!(list["items"], json!([item]));
    assert_eq!(
        shop.changes_of("catalog.attribute", id).await,
        ["created", "translated"]
    );
    let back = json!({"name": "", "choices": {"leather": null, "wool": ""}});
    let saved = set_attribute(&shop, id, "fr", back).await.unwrap();
    assert_eq!(saved.version, None);
    assert_eq!(count(&db, "attribute").await, 1);
}

/// A special value in one place can use another choice than the normal one.
#[sqlx::test]
async fn labels_follow_the_special_values(db: PgPool) {
    let shop = start(&db).await;
    material(&shop, "product").await;
    let mut product = book("B");
    product["attributes"] = json!({"material": ["leather"]});
    let id = shop.create(product).await.unwrap().id;
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR"});
    shop.run::<catalog::api::AddMarket>(market).await.unwrap();
    let channel = json!({"code": "web", "name": "Web", "market": "1"});
    shop.run::<catalog::api::AddChannel>(channel).await.unwrap();
    let wool =
        json!({"id": id.to_string(), "channel": "web", "attributes": {"material": ["wool"]}});
    shop.run::<catalog::api::SetSpecialValues>(wool)
        .await
        .unwrap();
    let here = shop.get("/products/1/values?channel=web").await;
    assert_eq!(
        here["labels"]["material"]["choices"],
        json!({"wool": "Wool"})
    );
    let normal = shop.get("/products/1/values").await;
    assert_eq!(
        normal["labels"]["material"]["choices"],
        json!({"leather": "Leather"})
    );
}

#[sqlx::test]
async fn wrong_translations_are_refused_together(db: PgPool) {
    let shop = start(&db).await;
    let shoes = category(&shop, "Shoes", "").await;
    let id = material(&shop, "product").await;
    let long = "é".repeat(101);
    let choices = json!({"leather": long, "steel": "Acier", "wool": "Laine"});
    let wrong = json!({"name": long, "choices": choices});
    assert_eq!(
        problems(set_attribute(&shop, id, "fr", wrong).await),
        [
            field("name", "too_long"),
            field("choices.leather", "too_long"),
            field("choices.steel", "unknown"),
        ]
    );
    assert_eq!(count(&db, "attribute").await, 0);
    let fits = json!({"name": "é".repeat(100), "choices": {"wool": "é".repeat(100)}});
    set_attribute(&shop, id, "fr", fits).await.unwrap();

    let wrong = json!({"name": "é".repeat(201), "description": "é".repeat(10_001)});
    let both = [field("name", "too_long"), field("description", "too_long")];
    assert_eq!(
        problems(set_category(&shop, shoes, "fr", wrong).await),
        both
    );
    let fits = json!({"name": "é".repeat(200), "description": "é".repeat(10_000)});
    set_category(&shop, shoes, "fr", fits).await.unwrap();

    for (language, code) in [("en", "invalid"), ("it", "unknown"), ("x", "unknown")] {
        let wrong = json!({"name": long});
        let expected = [field("language", code), field("name", "too_long")];
        assert_eq!(
            problems(set_attribute(&shop, id, language, wrong).await),
            expected
        );
        let refused = set_category(&shop, shoes, language, json!({"name": "x"})).await;
        assert_eq!(problems(refused), [field("language", code)]);
        let refused = set_words(&shop, language, json!([word("Size", None, "x")])).await;
        assert_eq!(problems(refused), [field("language", code)]);
    }
    for id in [77, 78] {
        let none = json!({"id": id.to_string(), "language": "fr", "name": "x"});
        let refused = shop.run::<TranslateCategory>(none.clone()).await;
        assert_eq!(refused.unwrap_err().kind(), "not_found");
        let refused = shop.run::<TranslateAttribute>(none).await;
        assert_eq!(refused.unwrap_err().kind(), "not_found");
    }
}

#[sqlx::test]
async fn one_word_counts_for_all_products(db: PgPool) {
    let shop = start(&db).await;
    let first = shop.create(t_shirt("A")).await.unwrap().id;
    let second = shop.create(t_shirt("B")).await.unwrap().id;
    // Another way to write the same words.
    let mut loud = t_shirt("C");
    loud["options"][1] = json!({"name": "COLOUR", "values": ["blue", "RED"]});
    for variant in loud["variants"].as_array_mut().unwrap() {
        let value = if variant["values"]["Colour"] == "Red" {
            "RED"
        } else {
            "blue"
        };
        let size = variant["values"]["Size"].clone();
        variant["values"] = json!({"Size": size, "COLOUR": value});
    }
    let loud = shop.create(loud).await.unwrap().id;
    let words = json!([
        word(" Colour ", None, " Couleur "),
        word("colour", Some("rEd "), "Rouge")
    ]);
    let saved = set_words(&shop, "fr", words).await.unwrap().words;
    assert_eq!(saved.len(), 2);
    let expected = ["Size: S, M", "Couleur: Blue, Rouge"];
    assert_eq!(options(&shop, first, "fr").await, expected);
    assert_eq!(options(&shop, second, "fr").await, expected);
    assert_eq!(
        options(&shop, loud, "fr").await,
        ["Size: S, M", "Couleur: blue, Rouge"]
    );
    let later = shop.create(t_shirt("D")).await.unwrap().id;
    assert_eq!(options(&shop, later, "fr").await, expected);
    assert_eq!(
        options(&shop, later, "de").await,
        ["Size: S, M", "Colour: Blue, Red"]
    );
    // The products and their IDs did not change.
    assert_eq!(shop.version(first).await, 1);
    let product = shop.read(first).await;
    let shown = shop
        .get(&format!("/products/{first}/values?language=fr"))
        .await;
    let ids = |product: &Value| {
        let options = product["options"].as_array().unwrap().clone();
        let values = options
            .iter()
            .flat_map(|o| o["values"].as_array().unwrap().clone());
        let values: Vec<_> = values.map(|value| value["id"].clone()).collect();
        (
            options.iter().map(|o| o["id"].clone()).collect::<Vec<_>>(),
            values,
        )
    };
    assert_eq!(ids(&product), ids(&shown));

    // A renamed value is another word.
    let mut change = json!({"options": product["options"].clone()});
    change["options"][1]["values"][1]["value"] = json!("Dark red");
    shop.edit(first, change).await.unwrap();
    assert_eq!(
        options(&shop, first, "fr").await[1],
        "Couleur: Blue, Dark red"
    );
    assert_eq!(
        options(&shop, second, "fr").await[1],
        "Couleur: Blue, Rouge"
    );

    let id = saved[1].id.unwrap();
    assert_eq!(shop.changes_of("catalog.word", id).await, ["translated"]);
    let one = shop.get(&format!("/words/{id}")).await;
    let version = json!(saved[1].version).to_string();
    let expected = json!({
        "id": id.to_string(), "version": version, "language": "fr", "option": "colour",
        "value": "rEd", "text": "Rouge",
    });
    assert_eq!(one, expected);
}

/// The database makes the lower case, and must do it for every script.
#[sqlx::test]
async fn words_ignore_the_case_in_every_script(db: PgPool) {
    let shop = start(&db).await;
    let mut product = book("B");
    product["options"] = json!([{"name": "ГРЁЗА", "values": ["ÉTÉ", "ΟΔΟΣ", "İ"]}]);
    product["variants"] = json!([{"sku": "b", "values": {"ГРЁЗА": "ÉTÉ"}}]);
    let id = shop.create(product).await.unwrap().id;
    let words = json!([
        word("грёза", None, "a"),
        word("грёза", Some("été"), "b"),
        word("Грёза", Some("οδος"), "c"),
        word("грёза", Some("İ"), "d"),
    ]);
    set_words(&shop, "fr", words).await.unwrap();
    assert_eq!(options(&shop, id, "fr").await, ["a: b, c, d"]);
    assert_eq!(untranslated(&shop, "fr", 100).await, [] as [Value; 0]);
}

#[sqlx::test]
async fn a_word_can_have_two_meanings(db: PgPool) {
    let shop = start(&db).await;
    let mut product = book("B");
    product["options"] = json!([
        {"name": "Colour", "values": ["Light"]}, {"name": "Weight", "values": ["Light", "Pale"]},
    ]);
    product["variants"][0]["values"] = json!({"Colour": "Light", "Weight": "Light"});
    let id = shop.create(product).await.unwrap().id;
    // Two values can also have the same translation, and an option the same text as its value.
    let words = json!([
        word("Colour", Some("Light"), "Clair"),
        word("Weight", Some("Light"), "Léger"),
        word("Weight", Some("Pale"), "Léger"),
        word("Weight", Some("Weight"), "x"),
    ]);
    set_words(&shop, "fr", words).await.unwrap();
    assert_eq!(
        options(&shop, id, "fr").await,
        ["Colour: Clair", "Weight: Léger, Léger"]
    );
    let list = shop.get("/words?language=fr&option= weight ").await;
    let values: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| &w["value"])
        .collect();
    assert_eq!(values, ["Light", "Pale", "Weight"]);
    let page = shop.get("/words?language=fr&limit=3").await;
    let next = format!("/words?language=fr&limit=3&after={}", text(&page["next"]));
    assert_eq!(shop.get(&next).await["items"].as_array().unwrap().len(), 1);
    assert_eq!(shop.get("/words?language=de").await["items"], json!([]));
}

#[sqlx::test]
async fn words_are_saved_together(db: PgPool) {
    let shop = start(&db).await;
    let long = "é".repeat(101);
    let wrong = json!([
        word(" ", Some(""), "x"),
        word(&long, Some(&long), &long),
        word("Size", Some("S"), "x"),
        word("SIZE", Some(" s"), "y"),
        word("Size", None, "Taille"),
    ]);
    let expected = [
        field("words[0].option", "required"),
        field("words[0].value", "required"),
        field("words[1].option", "too_long"),
        field("words[1].value", "too_long"),
        field("words[1].text", "too_long"),
        field("words[3]", "repeated"),
    ];
    assert_eq!(problems(set_words(&shop, "fr", wrong).await), expected);
    let many = |n: usize| {
        (0..n)
            .map(|n| word("Size", Some(&n.to_string()), "x"))
            .collect()
    };
    for n in [0, 501] {
        let refused = set_words(&shop, "fr", Value::Array(many(n))).await;
        assert_eq!(problems(refused), [field("words", "invalid")]);
    }
    assert_eq!(count(&db, "word").await, 0);
    let saved = set_words(&shop, "fr", Value::Array(many(500)))
        .await
        .unwrap();
    assert_eq!(saved.words.len(), 500);

    // Nothing is saved if one of them was changed by somebody else.
    let newest = |n: usize| json!(saved.words[n].version).to_string();
    let with = |mut word: Value, version: String| {
        word["version"] = json!(version);
        word
    };
    let one = with(word("Size", Some("1"), "one"), newest(1));
    set_words(&shop, "fr", json!([one])).await.unwrap();
    for stale in [
        with(word("Size", Some("1"), "uno"), newest(1)),
        word("Size", Some("1"), "uno"),
        with(word("Size", Some("new"), "uno"), newest(1)),
    ] {
        let words = json!([with(word("Size", Some("2"), "two"), newest(2)), stale]);
        let refused = set_words(&shop, "fr", words).await.unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }
    let changed = "SELECT count(*) FROM catalog.word WHERE text <> 'x'";
    let changed: i64 = sqlx::query_scalar(changed).fetch_one(&db).await.unwrap();
    assert_eq!(changed, 1);

    // In one request: removed, the same as before, new, and nothing to take back.
    let words = json!([
        with(word("Size", Some("2"), ""), newest(2)),
        with(word("Size", Some("3"), "x"), newest(3)),
        word("Size", None, "Taille"),
        word("Colour", None, " "),
        with(word("size", Some("4"), "four"), newest(4)),
    ]);
    let after = set_words(&shop, "fr", words).await.unwrap().words;
    assert_eq!((after[0].id, after[0].version), (None, None));
    assert_eq!(after[1], saved.words[3]);
    assert!(after[2].id.is_some() && after[2].version.is_some());
    assert_eq!((after[3].id, after[3].version), (None, None));
    assert_eq!(after[4].id, saved.words[4].id);
    assert_ne!(after[4].version, saved.words[4].version);
    let four = shop.get(&format!("/words/{}", after[4].id.unwrap())).await;
    assert_eq!(
        (&four["value"], &four["text"]),
        (&json!("4"), &json!("four"))
    );
    let removed = saved.words[2].id.unwrap();
    assert_eq!(
        shop.changes_of("catalog.word", removed).await,
        ["translated", "removed"]
    );
    let same = saved.words[3].id.unwrap();
    assert_eq!(shop.changes_of("catalog.word", same).await, ["translated"]);
}

/// Also after a translation was taken back and saved again, an old version is old.
#[sqlx::test]
async fn an_old_version_is_refused(db: PgPool) {
    let shop = start(&db).await;
    let shoes = category(&shop, "Shoes", "").await.to_string();
    let attribute = material(&shop, "product").await.to_string();
    let request = |id: &str, version: Value, name: &str| json!({"id": id, "language": "fr", "version": version, "name": name});
    let sent = |saved: SavedTranslation| match saved.version {
        Some(version) => json!(json!(version).to_string()),
        None => Value::Null,
    };
    let mut categories = Vec::new();
    let mut attributes = Vec::new();
    let (mut one, mut two) = (Value::Null, Value::Null);
    for name in ["a", "b", "", "c"] {
        let json = request(&shoes, one.clone(), name);
        one = sent(shop.run::<TranslateCategory>(json).await.unwrap());
        categories.push(one.clone());
        let json = request(&attribute, two.clone(), name);
        two = sent(shop.run::<TranslateAttribute>(json).await.unwrap());
        attributes.push(two.clone());
    }
    for old in 0..3 {
        let json = request(&shoes, categories[old].clone(), "x");
        let refused = shop.run::<TranslateCategory>(json).await.unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        let json = request(&attribute, attributes[old].clone(), "x");
        let refused = shop.run::<TranslateAttribute>(json).await.unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }
    // Another language has its own version, and nothing new gives no new version.
    set_category(&shop, 1, "de", json!({"name": "Schuhe"}))
        .await
        .unwrap();
    let same = shop
        .run::<TranslateCategory>(request(&shoes, one.clone(), "c"))
        .await;
    assert_eq!(sent(same.unwrap()), one);
    let same = shop
        .run::<TranslateAttribute>(request(&attribute, two.clone(), "c"))
        .await;
    assert_eq!(sent(same.unwrap()), two);
    assert_eq!(shop.changes_of("catalog.category", 1).await.len(), 6);
    assert_eq!(shop.changes_of("catalog.attribute", 1).await.len(), 5);
    let page = shop.get("/categories/1/translations?limit=1").await;
    assert_eq!(page["items"][0]["language"], "fr");
    let next = format!(
        "/categories/1/translations?limit=1&after={}",
        text(&page["next"])
    );
    assert_eq!(shop.get(&next).await["items"][0]["name"], "Schuhe");
}

#[sqlx::test]
async fn the_list_names_exactly_what_is_missing(db: PgPool) {
    let shop = start(&db).await;
    category(&shop, "Shoes", "For all").await;
    category(&shop, "Hats", " \n").await;
    material(&shop, "product").await;
    let old = json!({"code": "old", "name": "Old", "owner": "product", "kind": "text"});
    let old = shop.add_attribute(old).await.unwrap().id;
    shop.edit_attribute(old, json!({"archived": true}))
        .await
        .unwrap();
    shop.create(t_shirt("A")).await.unwrap();
    let mut other = t_shirt("B");
    other["options"][0]["name"] = json!("SIZE");
    for variant in other["variants"].as_array_mut().unwrap() {
        let values = variant["values"].clone();
        variant["values"] = json!({"SIZE": values["Size"], "Colour": values["Colour"]});
    }
    shop.create(other).await.unwrap();
    let mut gone = book("C");
    gone["options"] = json!([{"name": "Gone", "values": ["G"]}, {"name": "Size", "values": ["S"]}]);
    gone["variants"][0]["values"] = json!({"Gone": "G", "Size": "S"});
    let gone = shop.create(gone).await.unwrap().id;
    shop.set_state(gone, "archived").await.unwrap();

    let expected = [
        json!({"kind": "category", "id": "1", "field": "name", "text": "Shoes"}),
        json!({"kind": "category", "id": "1", "field": "description", "text": "For all"}),
        json!({"kind": "category", "id": "2", "field": "name", "text": "Hats"}),
        json!({"kind": "attribute", "id": "1", "text": "Material"}),
        json!({"kind": "choice", "id": "1", "code": "leather", "text": "Leather"}),
        json!({"kind": "choice", "id": "1", "code": "wool", "text": "Wool"}),
        json!({"kind": "option", "option": "Colour", "products": 2}),
        json!({"kind": "value", "option": "Colour", "value": "Blue", "products": 2}),
        json!({"kind": "value", "option": "Colour", "value": "Red", "products": 2}),
        json!({"kind": "option", "option": "SIZE", "products": 2}),
        json!({"kind": "value", "option": "SIZE", "value": "M", "products": 2}),
        json!({"kind": "value", "option": "SIZE", "value": "S", "products": 2}),
    ];
    for limit in [1, 2, 5, 6, 7, 100] {
        assert_eq!(untranslated(&shop, "fr", limit).await, expected, "{limit}");
    }

    // Translate every second one, and then exactly what the list names.
    for step in [2, 1] {
        for label in untranslated(&shop, "fr", 100).await.iter().step_by(step) {
            let id = label.get("id").map(support::number);
            match label["kind"].as_str().unwrap() {
                "category" => {
                    let new = json!({text(&label["field"]): "f"});
                    set_category(&shop, id.unwrap(), "fr", new).await.unwrap();
                }
                "attribute" => {
                    let new = json!({"name": "f"});
                    set_attribute(&shop, id.unwrap(), "fr", new).await.unwrap();
                }
                "choice" => {
                    let new = json!({"choices": {text(&label["code"]): "f"}});
                    set_attribute(&shop, id.unwrap(), "fr", new).await.unwrap();
                }
                _ => {
                    let new = json!({
                        "option": label["option"], "value": label["value"], "text": "f",
                    });
                    set_words(&shop, "fr", json!([new])).await.unwrap();
                }
            }
        }
        let left = untranslated(&shop, "fr", 3).await;
        let odd: Vec<_> = expected.iter().skip(1).step_by(2).cloned().collect();
        assert_eq!(left, if step == 2 { odd } else { vec![] });
    }
    // SC-002: nothing is in the main language any more.
    assert_eq!(options(&shop, 1, "fr").await, ["f: f, f", "f: f, f"]);
    assert_eq!(untranslated(&shop, "de", 100).await, expected);
}

#[sqlx::test]
async fn translations_go_with_what_they_translate(db: PgPool) {
    let shop = start(&db).await;
    let id = category(&shop, "Shoes", "").await;
    set_category(&shop, id, "fr", json!({"name": "Chaussures"}))
        .await
        .unwrap();
    let json = json!({"id": id.to_string()});
    shop.run::<DeleteCategory>(json).await.unwrap();
    assert_eq!(count(&db, "category").await, 0);

    let id = material(&shop, "product").await;
    let both = json!({"choices": {"leather": "Cuir", "wool": "Laine"}});
    set_attribute(&shop, id, "fr", both).await.unwrap();
    set_attribute(&shop, id, "de", json!({"choices": {"wool": "Wolle"}}))
        .await
        .unwrap();
    let before = version(&shop, "attributes", id, "fr").await;
    let leather = json!({"code": "leather", "name": "Hide"});
    let wool = json!({"code": "wool", "name": "Wool"});
    // A new name for a choice keeps its translation.
    let renamed = json!({"choices": [leather, wool]});
    shop.edit_attribute(id, renamed.clone()).await.unwrap();
    assert_eq!(version(&shop, "attributes", id, "fr").await, before);
    shop.edit_attribute(id, json!({"choices": [leather]}))
        .await
        .unwrap();
    assert_ne!(version(&shop, "attributes", id, "fr").await, before);
    assert_eq!(version(&shop, "attributes", id, "de").await, Value::Null);
    // The code comes back, but not the old translation.
    shop.edit_attribute(id, renamed).await.unwrap();
    let names = async || {
        let one = shop.get(&format!("/attributes/{id}?language=fr")).await;
        let choices = one["choices"].as_array().unwrap().iter();
        choices
            .map(|choice| text(&choice["name"]))
            .collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["Cuir", "Wool"]);

    // An archived attribute keeps its translations, but cannot get new ones.
    shop.edit_attribute(id, json!({"archived": true}))
        .await
        .unwrap();
    let refused = set_attribute(&shop, id, "fr", json!({"name": "x"})).await;
    assert_eq!(refused.unwrap_err().kind(), "conflict");
    shop.edit_attribute(id, json!({"archived": false}))
        .await
        .unwrap();
    assert_eq!(names().await, ["Cuir", "Wool"]);
}

#[sqlx::test]
async fn a_word_does_not_need_a_product(db: PgPool) {
    let shop = start(&db).await;
    let words = json!([word("Size", None, "Taille"), word("Size", Some("S"), "P")]);
    let saved = set_words(&shop, "fr", words).await.unwrap().words;
    let id = shop.create(t_shirt("A")).await.unwrap().id;
    assert_eq!(options(&shop, id, "fr").await[0], "Taille: P, M");
    let mut options = shop.read(id).await["options"].clone();
    options[0]["name"] = json!("Fit");
    shop.edit(id, json!({"options": options})).await.unwrap();
    assert_eq!(
        shop.get("/words?language=fr").await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let versions = saved.iter().map(|word| json!(word.version).to_string());
    let versions: Vec<_> = versions.collect();
    let back = json!([
        {"option": "size", "version": versions[0]},
        {"option": "size", "value": "s", "text": null, "version": versions[1]},
    ]);
    let back = set_words(&shop, "fr", back).await.unwrap();
    assert!(back.words.iter().all(|word| word.id.is_none()));
    assert_eq!(count(&db, "word").await, 0);
}

/// Two categories side by side can have the same translation, so that both can still be moved.
#[sqlx::test]
async fn the_same_translation_twice_is_allowed(db: PgPool) {
    let shop = start(&db).await;
    let (one, two) = (
        category(&shop, "Shoes", "").await,
        category(&shop, "Boots", "").await,
    );
    for id in [one, two] {
        set_category(&shop, id, "fr", json!({"name": "Chaussures"}))
            .await
            .unwrap();
    }
    let json = json!({"id": two.to_string(), "position": "first"});
    shop.run::<MoveCategory>(json).await.unwrap();
}

/// Each kind of translation keeps its language, also a hidden one.
#[sqlx::test]
async fn a_translated_language_stays(db: PgPool) {
    let shop = start(&db).await;
    let shoes = category(&shop, "Shoes", "").await;
    let hidden = material(&shop, "product").await;
    let refused = async |labels: i64| {
        let list = shop.get("/languages").await;
        let version = list["items"][1]["version"].clone();
        let main = json!({"id": "2", "version": version, "main": true});
        let main = shop.run::<EditLanguage>(main).await.unwrap_err();
        let remove = shop
            .run::<RemoveLanguage>(json!({"id": "2"}))
            .await
            .unwrap_err();
        for (error, name) in [(main, "main"), (remove, "id")] {
            let CommandError::Invalid(found) = &error else {
                panic!("{error:?}")
            };
            let message = &found.iter().next().unwrap().message;
            assert!(message.ends_with(&format!(": {labels}")), "{message}");
            assert_eq!(problems::<()>(Err(error)), [field(name, "in_use")]);
        }
        // Another language is free.
        shop.run::<RemoveLanguage>(json!({"id": "3"}))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO catalog.language (id, code, name, main) OVERRIDING SYSTEM VALUE
             VALUES (3, 'de', 'de', false)",
        )
        .execute(&db)
        .await
        .unwrap();
    };
    let both = json!({"name": "Chaussures", "description": "Pour tous"});
    set_category(&shop, shoes, "fr", both).await.unwrap();
    refused(2).await;
    let back = json!({"name": "", "description": ""});
    set_category(&shop, shoes, "fr", back).await.unwrap();
    let three = json!({"name": "Matière", "choices": {"leather": "Cuir", "wool": "Laine"}});
    set_attribute(&shop, hidden, "fr", three).await.unwrap();
    shop.edit_attribute(hidden, json!({"archived": true}))
        .await
        .unwrap();
    refused(3).await;
    shop.edit_attribute(hidden, json!({"archived": false}))
        .await
        .unwrap();
    let back = json!({"name": "", "choices": {"leather": "", "wool": ""}});
    set_attribute(&shop, hidden, "fr", back).await.unwrap();
    let saved = set_words(&shop, "fr", json!([word("Size", None, "Taille")]))
        .await
        .unwrap();
    refused(1).await;
    let version = json!(saved.words[0].version).to_string();
    let back = json!([{"option": "Size", "version": version}]);
    set_words(&shop, "fr", back).await.unwrap();
    shop.run::<RemoveLanguage>(json!({"id": "2"}))
        .await
        .unwrap();
}
