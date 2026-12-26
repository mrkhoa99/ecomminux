//! Images of products. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddCategory, AddChannel, AddLanguage, AddMarket, EditLanguage, PlaceProducts, RemoveLanguage,
    SetImages,
};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, number, problems, shop, t_shirt, text};

async fn languages(shop: &Shop) {
    for code in ["en", "fr", "de"] {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
}

fn new(file: i64) -> Value {
    json!({"file": file.to_string()})
}

fn kept(id: i64) -> Value {
    json!({"id": id.to_string()})
}

/// The IDs of the images in the answer.
fn ids(answer: &Value) -> Vec<i64> {
    let items = answer["images"]["items"].as_array().unwrap().iter();
    items.map(|image| number(&image["id"])).collect()
}

/// How often the kernel says that a file is used.
async fn uses(shop: &Shop, file: i64) -> i32 {
    let sql = "SELECT uses FROM kernel.file WHERE id = $1";
    let uses = sqlx::query_scalar(sql).bind(file);
    uses.fetch_one(shop.database.read()).await.unwrap()
}

/// The ID of an option value, such as "Red".
fn value(product: &Value, name: &str) -> String {
    let options = product["options"].as_array().unwrap().iter();
    let mut values = options.flat_map(|option| option["values"].as_array().unwrap());
    text(&values.find(|value| value["value"] == name).unwrap()["id"])
}

/// The images of the variant with this SKU.
fn of_variant(product: &Value, sku: &str) -> Vec<i64> {
    let mut variants = product["variants"].as_array().unwrap().iter();
    let variant = variants.find(|variant| variant["sku"] == sku).unwrap();
    let images = variant["images"].as_array().unwrap().iter();
    images.map(number).collect()
}

// Story 1

#[sqlx::test]
async fn products_with_the_same_file_both_show_it(db: PgPool) {
    let shop = shop(&db).await;
    let file = shop.photo().await;
    for name in ["a", "b"] {
        let id = shop.create(book(name)).await.unwrap().id;
        shop.set_images(id, json!([new(file)])).await.unwrap();
    }
    let list = shop.get("/products").await;
    let [first, second] = [0, 1].map(|place| &list["items"][place]["image"]["address"]);
    assert!(first.is_string());
    assert_eq!(first, second);
}

#[sqlx::test]
async fn staff_choose_the_images_and_their_order(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let before = shop.read(id).await;
    assert_eq!(before["images"], json!({"version": "1", "items": []}));
    let list = shop.get("/products").await;
    assert_eq!(list["items"][0]["image"], Value::Null);

    let mut files = Vec::new();
    for _ in 0..4 {
        files.push(shop.photo().await);
    }
    let images: Vec<_> = files.iter().copied().map(new).collect();
    let saved = shop.set_images(id, json!(images)).await.unwrap();
    assert_eq!(saved.version.number(), 2);
    let product = shop.read(id).await;
    assert_eq!(ids(&product), saved.images);
    assert_eq!(product["version"], before["version"]);
    let first = &product["images"]["items"][0];
    assert_eq!(first["width"], 800);
    assert_eq!(first["height"], 600);
    assert_eq!(first["type"], "image/jpeg");
    assert_eq!(first["text"], Value::Null);
    let main = json!({"address": first["address"], "width": 800, "height": 600, "copies": [], "text": null});
    let list = shop.get("/products").await;
    assert_eq!(list["items"][0]["image"], main);

    // The third is now the first, and the second is gone.
    let [a, b, c, d] = saved.images[..] else {
        panic!("{saved:?}")
    };
    let order = json!([kept(c), kept(a), kept(d)]);
    shop.set_images(id, order).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(ids(&product), [c, a, d]);
    assert_eq!(uses(&shop, files[1]).await, 0);
    assert_eq!(uses(&shop, files[2]).await, 1);
    let list = shop.get("/products").await;
    let main = &product["images"]["items"][0]["address"];
    assert_eq!(list["items"][0]["image"]["address"], *main);
    let gone = shop.set_images(id, json!([kept(b)])).await;
    assert_eq!(problems(gone), [field("images[0].id", "unknown")]);

    let changes = shop.changes(id).await;
    assert_eq!(changes, ["created", "images_changed", "images_changed"]);
    shop.set_images(id, json!([])).await.unwrap();
    assert_eq!(ids(&shop.read(id).await), Vec::<i64>::new());
}

#[sqlx::test]
async fn all_problems_are_named_and_nothing_is_saved(db: PgPool) {
    let shop = shop(&db).await;
    languages(&shop).await;
    let id = shop.create(t_shirt("a")).await.unwrap().id;
    let other = shop.create(t_shirt("b")).await.unwrap().id;
    let foreign = value(&shop.read(other).await, "Red");
    let (old, good) = (shop.photo().await, shop.photo().await);
    let first = shop.set_images(id, json!([new(old)])).await.unwrap().images[0];

    let strange = shop.sent(&support::TEST, None).await;
    let of_others = shop.sent(&Caller::system("other"), Some((1, 1))).await;
    let wrong = json!([
        kept(first), new(old), new(good), new(strange), new(of_others), new(999), kept(999), {},
        {"id": first.to_string(), "file": "1"},
        {"file": shop.photo().await.to_string(), "linked_to": [foreign], "text": "x".repeat(501),
         "translations": {"fr": "a\u{7}", "en": "a", "it": "a"}},
        new(good),
    ]);
    let mut found = problems(shop.set_images(id, wrong).await);
    found.sort();
    let mut expected = [
        field("images[1].file", "repeated"),
        field("images[3].file", "unreadable"),
        field("images[4].file", "not_found"),
        field("images[5].file", "not_found"),
        field("images[6].id", "unknown"),
        field("images[7]", "invalid"),
        field("images[8]", "invalid"),
        field("images[9].linked_to[0]", "unknown"),
        field("images[9].text", "too_long"),
        field("images[9].translations.en", "invalid"),
        field("images[9].translations.fr", "invalid"),
        field("images[9].translations.it", "unknown"),
        field("images[10].file", "repeated"),
    ];
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(ids(&shop.read(id).await), [first]);
    assert_eq!(uses(&shop, good).await, 0);
}

#[sqlx::test]
async fn a_product_has_at_most_100_images(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let mut images = Vec::new();
    for _ in 0..101 {
        images.push(new(shop.photo().await));
    }
    let too_many = shop.set_images(id, json!(images)).await;
    assert_eq!(problems(too_many), [field("images", "too_many")]);
    images.pop();
    let saved = shop.set_images(id, json!(images)).await.unwrap();
    assert_eq!(saved.images.len(), 100);
}

#[sqlx::test]
async fn an_old_copy_of_the_images_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let set = async |version: &str| {
        let images = [new(shop.photo().await)];
        let json = json!({"id": id.to_string(), "version": version, "images": images});
        shop.run::<SetImages>(json).await
    };
    let read = shop.version(id).await.to_string();
    set("1").await.unwrap();
    assert!(matches!(set("1").await, Err(CommandError::Conflict(_))));
    // An edit of the product and one of its images do not get in the way of each other.
    let edit = json!({"id": id.to_string(), "version": read, "name": "New"});
    shop.run::<catalog::api::EditProduct>(edit).await.unwrap();
    set("2").await.unwrap();

    // The same images again change nothing.
    let count = shop.changes(id).await.len();
    let images = ids(&shop.read(id).await);
    let same = shop.set_images(id, json!([kept(images[0])])).await.unwrap();
    assert_eq!(same.version.number(), 3);
    assert_eq!(shop.changes(id).await.len(), count);

    // A file can be removed and added again in one request.
    let sql = "SELECT file_id FROM catalog.product_image WHERE product_id = $1";
    let file: i64 = sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(&db)
        .await
        .unwrap();
    let again = shop.set_images(id, json!([new(file)])).await.unwrap();
    assert_ne!(again.images, images);
    assert_eq!(uses(&shop, file).await, 1);
}

#[sqlx::test]
async fn an_archived_product_keeps_its_images(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let file = shop.photo().await;
    let saved = shop.set_images(id, json!([new(file)])).await.unwrap();
    // Without an image, a product can be on sale too.
    let bare = shop.create(book("b")).await.unwrap().id;
    shop.set_state(bare, "active").await.unwrap();

    shop.set_state(id, "archived").await.unwrap();
    let refused = shop.set_images(id, json!([])).await;
    assert!(matches!(refused, Err(CommandError::Conflict(_))));
    assert_eq!(ids(&shop.read(id).await), saved.images);
    assert_eq!(uses(&shop, file).await, 1);
    shop.set_state(id, "draft").await.unwrap();
    shop.set_images(id, json!([])).await.unwrap();

    let unknown = json!({"id": "999", "version": "1", "images": []});
    let unknown = shop.run::<SetImages>(unknown).await;
    assert_eq!(unknown.unwrap_err(), CommandError::NotFound("product"));
}

// Story 2

#[sqlx::test]
async fn a_variant_has_its_own_images_first(db: PgPool) {
    let shop = shop(&db).await;
    let mut shirt = t_shirt("a");
    shirt["options"][1]["values"] = json!(["Blue", "Red", "Orange"]);
    let orange = json!({"sku": "a-s-orange", "values": {"Size": "S", "Colour": "Orange"}});
    shirt["variants"].as_array_mut().unwrap().push(orange);
    let id = shop.create(shirt).await.unwrap().id;
    let product = shop.read(id).await;
    let (red, orange, small) = (
        value(&product, "Red"),
        value(&product, "Orange"),
        value(&product, "S"),
    );
    let mut images = Vec::new();
    // The table of the spec.
    for linked_to in [
        json!([]),
        json!([red]),
        json!([red, orange]),
        json!([red, small]),
    ] {
        let file = shop.photo().await.to_string();
        images.push(json!({"file": file, "linked_to": linked_to}));
    }
    let saved = shop.set_images(id, json!(images)).await.unwrap();
    let [label, one, both, worn] = saved.images[..] else {
        panic!("{saved:?}")
    };
    let product = shop.read(id).await;
    assert_eq!(of_variant(&product, "a-m-red"), [one, both, label]);
    assert_eq!(of_variant(&product, "a-s-red"), [one, both, worn, label]);
    assert_eq!(of_variant(&product, "a-s-orange"), [both, label]);
    assert_eq!(of_variant(&product, "a-m-blue"), [label]);
    assert_eq!(product["images"]["items"][1]["linked_to"], json!([red]));

    // A new size and a new option need no other request.
    let options = |colour: &str| {
        json!([
            {"id": product["options"][0]["id"], "name": "Size", "values": [
                {"id": small, "value": "S"}, {"id": value(&product, "M"), "value": "M"},
                {"value": "XL"}]},
            {"id": product["options"][1]["id"], "name": "Colour", "values": [
                {"id": value(&product, "Blue"), "value": "Blue"}, {"id": red, "value": colour},
                {"id": orange, "value": "Orange"}]},
        ])
    };
    let large = json!([{"sku": "a-xl-red", "values": {"Size": "XL", "Colour": "Dark red"}}]);
    let edit = json!({"options": options("Dark red"), "variants": large});
    shop.edit(id, edit).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(of_variant(&product, "a-xl-red"), [one, both, label]);
    let mut options = product["options"].clone();
    let fit = json!({"name": "Fit", "values": [{"value": "Slim"}]});
    options.as_array_mut().unwrap().push(fit);
    let variants = product["variants"].as_array().unwrap().iter();
    let variants = variants.map(|v| json!({"id": v["id"], "values": {"Fit": "Slim"}}));
    let edit = json!({"options": options, "variants": variants.collect::<Vec<_>>()});
    shop.edit(id, edit).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(of_variant(&product, "a-s-red"), [one, both, worn, label]);

    // Only the links that are sent change.
    let list = json!([kept(one), {"id": worn.to_string(), "linked_to": []}]);
    shop.set_images(id, list).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(of_variant(&product, "a-m-red"), [one, worn]);
    // Without a match, the variant has only those for all.
    shop.set_images(id, json!([kept(one)])).await.unwrap();
    let product = shop.read(id).await;
    assert_eq!(of_variant(&product, "a-m-blue"), Vec::<i64>::new());
    assert!(shop.get("/products").await["items"][0]["image"].is_object());
}

#[sqlx::test]
async fn a_value_with_an_image_cannot_be_removed(db: PgPool) {
    let shop = shop(&db).await;
    let mut shirt = t_shirt("a");
    // No variant uses it, so only the image is in the way.
    shirt["options"][1]["values"] = json!(["Blue", "Red", "Green"]);
    let id = shop.create(shirt).await.unwrap().id;
    let product = shop.read(id).await;
    let file = shop.photo().await.to_string();
    let images = json!([{"file": file, "linked_to": [value(&product, "Green")]}]);
    let image = shop.set_images(id, images).await.unwrap().images[0];

    let mut options = product["options"].clone();
    options[1]["values"].as_array_mut().unwrap().pop();
    let edit = json!({"options": options});
    let refused = shop.edit(id, edit.clone()).await;
    let Err(CommandError::Invalid(found)) = &refused else {
        panic!("{refused:?}")
    };
    let message = &found.iter().next().unwrap().message;
    assert!(message.ends_with(&format!(": {image}")), "{message}");
    assert_eq!(problems(refused), [field("options", "in_use")]);

    let unlinked = json!([{"id": image.to_string(), "linked_to": []}]);
    shop.set_images(id, unlinked).await.unwrap();
    shop.edit(id, edit).await.unwrap();
}

// Story 3

#[sqlx::test]
async fn a_reader_gets_the_text_in_their_language(db: PgPool) {
    let shop = shop(&db).await;
    languages(&shop).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let (first, second) = (shop.photo().await.to_string(), shop.photo().await);
    let images = json!([
        {"file": first, "text": " Red shirt ", "translations": {"FR": "Chemise rouge"}},
        new(second),
    ]);
    let saved = shop.set_images(id, images).await.unwrap();
    let read = async |language: &str| {
        let page = shop
            .get(&format!("/products/{id}/values?language={language}"))
            .await;
        let items = page["images"]["items"].as_array().unwrap().clone();
        items
            .iter()
            .map(|image| image["text"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(read("fr").await, [json!("Chemise rouge"), Value::Null]);
    assert_eq!(read("de").await, [json!("Red shirt"), Value::Null]);
    assert_eq!(read("en").await, [json!("Red shirt"), Value::Null]);
    let all = shop.get(&format!("/products/{id}/images")).await;
    let translations = &all["items"][0]["translations"];
    assert_eq!(*translations, json!({"fr": "Chemise rouge"}));
    assert_eq!(all["items"][1]["translations"], json!({}));

    // Moving an image keeps its texts, and only what is sent changes.
    let [a, b] = saved.images[..] else {
        panic!("{saved:?}")
    };
    shop.set_images(id, json!([kept(b), kept(a)]))
        .await
        .unwrap();
    assert_eq!(read("fr").await, [Value::Null, json!("Chemise rouge")]);
    let change = json!([
        {"id": b.to_string(), "translations": {"de": "Etikett"}},
        {"id": a.to_string(), "text": "", "translations": {"fr": null}},
    ]);
    shop.set_images(id, change).await.unwrap();
    assert_eq!(read("fr").await, [Value::Null, Value::Null]);
    assert_eq!(read("de").await, [json!("Etikett"), Value::Null]);
}

#[sqlx::test]
async fn a_main_image_has_a_text_in_a_channel(db: PgPool) {
    let shop = shop(&db).await;
    languages(&shop).await;
    let id = shop.create(book("a")).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    let file = shop.photo().await.to_string();
    let images = json!([{"file": file, "text": "Book", "translations": {"fr": "Livre"}}]);
    shop.set_images(id, images).await.unwrap();
    let market = json!({"code": "fr", "name": "France", "currency": "EUR", "offers_all": true});
    let market = shop.run::<AddMarket>(market).await.unwrap().id;
    let channel = json!({"market": market.to_string(), "code": "web", "name": "Web"});
    let channel = shop.run::<AddChannel>(channel).await.unwrap().id;
    for (query, text) in [
        ("", "Book"),
        ("?language=fr", "Livre"),
        ("?language=de", "Book"),
    ] {
        let page = shop
            .get(&format!("/channels/{channel}/products{query}"))
            .await;
        assert_eq!(page["items"][0]["image"]["text"], text);
    }
    let category = json!({"name": "Books"});
    let category = shop.run::<AddCategory>(category).await.unwrap().id;
    let place = json!({"id": category.to_string(), "put": [id.to_string()]});
    shop.run::<PlaceProducts>(place).await.unwrap();
    let page = shop.get(&format!("/categories/{category}/products")).await;
    assert_eq!(page["items"][0]["image"]["text"], "Book");
}

#[sqlx::test]
async fn products_without_a_text_are_found(db: PgPool) {
    let shop = shop(&db).await;
    languages(&shop).await;
    let texts = [
        ("both", json!([{"text": "a", "translations": {"fr": "a"}}])),
        (
            "main",
            json!([{"text": "a", "translations": {"fr": "a"}}, {"text": "a"}]),
        ),
        ("french", json!([{"translations": {"fr": "a"}}])),
        ("german", json!([{"translations": {"de": "a"}}])),
        ("nothing", json!([{}])),
        ("no images", json!([])),
        ("archived", json!([{}])),
    ];
    let mut last = 0;
    for (name, mut images) in texts {
        let product = json!({"name": name, "variants": [{"sku": name}]});
        last = shop.create(product).await.unwrap().id;
        for image in images.as_array_mut().unwrap() {
            image["file"] = json!(shop.photo().await.to_string());
        }
        shop.set_images(last, images).await.unwrap();
    }
    shop.set_state(last, "archived").await.unwrap();
    let missing = async |query: &str| shop.list(&format!("without_image_text_in={query}")).await;
    assert_eq!(missing("fr").await, ["main", "german", "nothing"]);
    assert_eq!(missing("en").await, ["french", "german", "nothing"]);
    assert_eq!(missing("de").await, ["both", "main", "french", "nothing"]);
    assert_eq!(missing("fr&state=archived").await, ["archived"]);
}

#[sqlx::test]
async fn texts_keep_their_language(db: PgPool) {
    let shop = shop(&db).await;
    languages(&shop).await;
    let id = shop.create(book("a")).await.unwrap().id;
    let file = shop.photo().await.to_string();
    let images = json!([{"file": file, "text": "a", "translations": {"fr": "b"}}]);
    let image = shop.set_images(id, images).await.unwrap().images[0];
    let page = shop.get("/languages").await;
    let language = |code: &str| {
        let mut items = page["items"].as_array().unwrap().iter();
        items.find(|item| item["code"] == code).unwrap().clone()
    };
    let (french, german) = (language("fr"), language("de"));
    let remove = async |language: &Value| {
        shop.run::<RemoveLanguage>(json!({"id": language["id"]}))
            .await
    };
    assert_eq!(problems(remove(&french).await), [field("id", "in_use")]);
    let main = json!({"id": german["id"], "version": german["version"], "main": true});
    let refused = shop.run::<EditLanguage>(main.clone()).await;
    assert_eq!(problems(refused), [field("main", "in_use")]);

    let clear = json!([{"id": image.to_string(), "translations": {"fr": ""}}]);
    shop.set_images(id, clear).await.unwrap();
    remove(&french).await.unwrap();
    shop.run::<EditLanguage>(main).await.unwrap();
}
