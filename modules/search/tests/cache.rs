//! Which kept pages an edit clears. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use catalog::api::{
    AddAttribute, AddChannel, AddLanguage, EditAttribute, EditChannel, EditLanguage, EditMarket,
    EditProduct, PlaceProducts, RemoveLanguage, SetImages, SetOffers, SetProductState,
    TranslateAttribute, TranslateWords,
};
use ecomminux_kernel::index::Indexer;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::edits::allow_rebuild;
use support::{Cached, Shop, active, category, open_shop, photo, product, ready, work};

/// Each with its name in the tests. The category 1 is the kitchen with a mug and a pan, 2 the living room with
/// a sofa, and 3 is empty. A lamp is in none.
const PAGES: [(&str, &str); 16] = [
    ("kitchen", "products?channel=web&category=1"),
    ("kitchen, one", "products?channel=web&category=1&limit=1"),
    (
        "kitchen by name",
        "products?channel=web&category=1&sort=name",
    ),
    (
        "kitchen, wood",
        "products?channel=web&category=1&attributes=material:wood",
    ),
    ("kitchen, filters", "filters?channel=web&category=1"),
    ("living", "products?channel=web&category=2"),
    (
        "living by name",
        "products?channel=web&category=2&sort=name",
    ),
    ("living, filters", "filters?channel=web&category=2"),
    ("garden", "products?channel=web&category=3"),
    ("all", "products?channel=web"),
    ("all, one", "products?channel=web&limit=1"),
    ("all by name", "products?channel=web&sort=name"),
    ("all, filters", "filters?channel=web"),
    ("words", "products?channel=web&words=pan"),
    ("app", "products?channel=app"),
    ("app, filters", "filters?channel=app"),
];

const KITCHEN: [&str; 5] = [
    "kitchen",
    "kitchen, one",
    "kitchen by name",
    "kitchen, wood",
    "kitchen, filters",
];
const ALL: [&str; 5] = ["all", "all, one", "all by name", "all, filters", "words"];

struct Test {
    shop: Shop,
    cached: Cached,
    indexer: Box<Indexer>,
}

/// The products are the mug 1, the pan 2, the sofa 3 and the lamp 4. The app only offers the sofa.
async fn prepare(db: &PgPool) -> Test {
    let shop = open_shop(db).await;
    let channel = json!({"market": "1", "code": "app", "name": "App", "open": true});
    shop.run::<AddChannel>(channel).await.unwrap();
    let mug = json!({"name": "Mug", "attributes": {"material": "steel"},
        "options": [{"name": "Size", "values": ["S", "M"]}],
        "variants": [{"sku": "MUG-S", "values": {"Size": "S"}},
            {"sku": "MUG-M", "values": {"Size": "M"}}]});
    let mug = active(&shop, mug).await;
    let pan = product(&shop, "Pan", json!({"material": "wood"})).await;
    let sofa = product(&shop, "Sofa", json!({"material": "leather"})).await;
    let lamp = product(&shop, "Lamp", json!({})).await;
    assert_eq!([mug, pan, sofa, lamp], [1, 2, 3, 4]);
    let offers = json!({"channel": "app", "products": ["1", "2", "4"], "offered": "no"});
    shop.run::<SetOffers>(offers).await.unwrap();
    category(&shop, "Kitchen", None, &[mug, pan]).await;
    category(&shop, "Living", None, &[sofa]).await;
    category(&shop, "Garden", None, &[]).await;
    let indexer = ready(&shop).await;
    let cached = shop.cached().await;
    let mut test = Test {
        shop,
        cached,
        indexer,
    };
    let all: Vec<_> = PAGES.iter().map(|(name, _)| *name).collect();
    assert_eq!(test.made_again().await, all);
    assert_eq!(test.made_again().await, [""; 0]);
    test
}

impl Test {
    /// Updates the index, and waits as long as an old answer may be given. Then it asks for all pages, and
    /// gives those that were not kept. All must be right.
    async fn made_again(&mut self) -> Vec<&'static str> {
        work(&mut self.indexer).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut made = Vec::new();
        for (name, address) in PAGES {
            let address = format!("/search/{address}");
            let (answer, was_kept) = self.cached.get(&address).await;
            assert_eq!(answer, self.shop.get(None, &address).await, "{name}");
            if !was_kept {
                made.push(name);
            }
        }
        made
    }

    async fn version(&self, table: &str, id: &str) -> String {
        let sql = format!("SELECT version::text FROM catalog.{table} WHERE id = {id}");
        self.shop.texts(&sql).await.remove(0)
    }

    async fn edit(&mut self, id: &str, mut json: Value) -> Vec<&'static str> {
        json["id"] = json!(id);
        json["version"] = json!(self.version("product", id).await);
        self.shop.run::<EditProduct>(json).await.unwrap();
        self.made_again().await
    }

    /// The mug has two variants. This is the first.
    async fn edit_variant(&mut self, mut json: Value) -> Vec<&'static str> {
        let id = "SELECT id::text FROM catalog.variant WHERE sku = 'MUG-S'";
        json["id"] = json!(self.shop.texts(id).await[0]);
        self.edit("1", json!({"variants": [json]})).await
    }

    async fn place(&mut self, json: Value) -> Vec<&'static str> {
        self.shop.run::<PlaceProducts>(json).await.unwrap();
        self.made_again().await
    }
}

#[sqlx::test]
async fn an_edited_product_clears_the_pages_that_it_changes(db: PgPool) {
    let mut test = prepare(&db).await;
    let nothing = [""; 0];
    let renamed = test.edit("2", json!({"name": "Big pan"})).await;
    let expected = [
        "kitchen",
        "kitchen by name",
        "kitchen, wood",
        "all",
        "all by name",
        "words",
    ];
    assert_eq!(renamed, expected);
    let described = test.edit("2", json!({"description": "For eggs"})).await;
    assert_eq!(described, nothing);
    let private = test.edit("2", json!({"attributes": {"margin": "3"}})).await;
    assert_eq!(private, nothing);
    let of_wood = test.edit("1", json!({"attributes": {"material": "wood"}}));
    let expected = ["kitchen, wood", "kitchen, filters", "all, filters"];
    assert_eq!(of_wood.await, expected);
    let heavy = test.edit_variant(json!({"attributes": {"weight": "3"}}));
    assert_eq!(heavy.await, expected);
    let gone = test.edit_variant(json!({"archived": true})).await;
    // Its SKU is not found any more.
    let mut expected = vec!["kitchen by name"];
    expected.extend(["kitchen, wood", "kitchen, filters"]);
    expected.extend(["all by name", "all, filters", "words"]);
    assert_eq!(gone, expected);
}

/// Numbers are not among the short texts of the index.
#[sqlx::test]
async fn another_number_clears_the_filters(db: PgPool) {
    let mut test = prepare(&db).await;
    let width = json!({"code": "depth", "name": "Depth", "owner": "product", "kind": "number", "public": true});
    test.shop.run::<AddAttribute>(width).await.unwrap();
    test.edit("1", json!({"attributes": {"depth": "5"}})).await;
    let expected = ["kitchen, wood", "kitchen, filters", "all, filters"];
    let deeper = test.edit("1", json!({"attributes": {"depth": "6"}})).await;
    assert_eq!(deeper, expected);
}

#[sqlx::test]
async fn a_product_that_comes_or_goes_clears_only_its_categories(db: PgPool) {
    let mut test = prepare(&db).await;
    let into = json!({"id": "1", "put": ["4"], "position": "last"});
    assert_eq!(test.place(into).await, KITCHEN);
    let first = json!({"id": "1", "put": ["4"], "position": "first"});
    let expected = ["kitchen", "kitchen, one", "kitchen, wood"];
    assert_eq!(test.place(first).await, expected);
    let out = json!({"id": "1", "remove": ["4"]});
    assert_eq!(test.place(out).await, KITCHEN);
    let into = json!({"id": "3", "put": ["4"], "position": "last"});
    assert_eq!(test.place(into).await, ["garden"]);
    for state in ["draft", "active"] {
        let version = test.version("product", "4").await;
        let json = json!({"id": "4", "version": version, "state": state});
        test.shop.run::<SetProductState>(json).await.unwrap();
        let mut expected = vec!["garden"];
        expected.extend(ALL);
        assert_eq!(test.made_again().await, expected, "{state}");
    }
    let offers = json!({"channel": "app", "products": ["2"], "offered": "yes"});
    test.shop.run::<SetOffers>(offers).await.unwrap();
    assert_eq!(test.made_again().await, ["app", "app, filters"]);
}

#[sqlx::test]
async fn an_image_clears_the_pages_that_show_it(db: PgPool) {
    let mut test = prepare(&db).await;
    let file = photo(&test.shop).await.to_string();
    let images = json!({"id": "3", "version": "1", "images": [{"file": file}]});
    test.shop.run::<SetImages>(images).await.unwrap();
    let expected = ["living", "living by name", "all", "all by name", "app"];
    assert_eq!(test.made_again().await, expected);
}

#[sqlx::test]
async fn a_change_of_the_shop_clears_what_it_concerns(db: PgPool) {
    let mut test = prepare(&db).await;
    for (open, field) in [(false, "open"), (true, "open"), (true, "name")] {
        let version = test.version("channel", "2").await;
        let mut json = json!({"channel": "app", "version": version, "open": open});
        if field == "name" {
            json["name"] = json!("Telephone");
        }
        test.shop.run::<EditChannel>(json).await.unwrap();
        let expected: &[_] = match field {
            "open" => &["app", "app, filters"],
            _ => &[],
        };
        assert_eq!(test.made_again().await, expected);
    }
    let of_attributes = [
        "kitchen, wood",
        "kitchen, filters",
        "living, filters",
        "all, filters",
        "app, filters",
    ];
    for json in [
        json!({"name": "Made of"}),
        json!({"public": false}),
        json!({"public": true}),
    ] {
        let mut json = json;
        json["id"] = json!("1");
        json["version"] = json!(test.version("attribute", "1").await);
        test.shop.run::<EditAttribute>(json).await.unwrap();
        assert_eq!(test.made_again().await, of_attributes);
    }
    let all: Vec<_> = PAGES.iter().map(|(name, _)| *name).collect();
    for open in [false, true] {
        let version = test.version("market", "1").await;
        let json = json!({"id": "1", "version": version, "open": open});
        test.shop.run::<EditMarket>(json).await.unwrap();
        assert_eq!(test.made_again().await, all);
    }
}

#[sqlx::test]
async fn languages_and_translations_clear_what_they_change(db: PgPool) {
    let mut test = prepare(&db).await;
    let all: Vec<_> = PAGES.iter().map(|(name, _)| *name).collect();
    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        test.shop.run::<AddLanguage>(language).await.unwrap();
        assert_eq!(test.made_again().await, all);
    }
    let french = "/search/filters?channel=web&category=1&language=fr";
    let kept = async |test: &Test| {
        let (answer, was_kept) = test.cached.get(french).await;
        assert_eq!(answer, test.shop.get(None, french).await);
        (answer.1, was_kept)
    };
    kept(&test).await;
    let material = json!({"id": "1", "language": "fr", "name": "Matière"});
    test.shop.run::<TranslateAttribute>(material).await.unwrap();
    test.made_again().await;
    let (answer, was_kept) = kept(&test).await;
    assert!(!was_kept && answer.to_string().contains("Matière"));
    let size = json!({"language": "fr", "words": [{"option": "Size", "text": "Taille"}]});
    test.shop.run::<TranslateWords>(size).await.unwrap();
    test.made_again().await;
    let (answer, was_kept) = kept(&test).await;
    assert!(!was_kept && answer.to_string().contains("Taille"));
    assert!(kept(&test).await.1);
}

/// The main one can only change while nothing is translated.
#[sqlx::test]
async fn another_main_language_and_a_removed_one_clear_all(db: PgPool) {
    let mut test = prepare(&db).await;
    let all: Vec<_> = PAGES.iter().map(|(name, _)| *name).collect();
    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        test.shop.run::<AddLanguage>(language).await.unwrap();
    }
    test.made_again().await;
    let version = test.version("language", "2").await;
    let json = json!({"id": "2", "version": version, "main": true});
    test.shop.run::<EditLanguage>(json).await.unwrap();
    assert_eq!(test.made_again().await, all);
    let english = "/search/products?channel=web&language=en";
    assert_eq!(test.cached.get(english).await.0.0, 200);
    let json = json!({"id": "1"});
    test.shop.run::<RemoveLanguage>(json).await.unwrap();
    assert_eq!(test.made_again().await, all);
    let removed = test.shop.get(None, english).await;
    assert_ne!(removed.0, 200);
    assert_eq!(test.cached.get(english).await, (removed, false));
}

#[sqlx::test]
async fn a_rebuild_clears_everything_once_at_its_end(db: PgPool) {
    let mut test = prepare(&db).await;
    let last = "SELECT coalesce(max(id), 0) FROM kernel.cache_clear";
    let last = test.shop.number(last).await;
    allow_rebuild(&test.shop).await;
    let made = test.made_again().await;
    assert_eq!(made.len(), PAGES.len());
    let clears = format!("SELECT tags::text FROM kernel.cache_clear WHERE id > {last}");
    assert_eq!(test.shop.texts(&clears).await, ["{search.products}"]);
}

/// SC-003.
#[sqlx::test]
async fn a_new_name_leaves_nineteen_of_twenty_categories(db: PgPool) {
    let shop = open_shop(&db).await;
    let mut pages = Vec::new();
    for number in 1..=20 {
        let id = product(&shop, &format!("Thing {number}"), json!({})).await;
        category(&shop, &format!("Category {number}"), None, &[id]).await;
        pages.push(format!("/search/products?channel=web&category={number}"));
    }
    let mut indexer = ready(&shop).await;
    let cached = shop.cached().await;
    for page in &pages {
        let ((status, list), was_kept) = cached.get(page).await;
        assert_eq!((status, was_kept), (200, false));
        assert_eq!(list["items"].as_array().unwrap().len(), 1);
    }
    let version = "SELECT version::text FROM catalog.product WHERE id = 7";
    let version = shop.texts(version).await.remove(0);
    let json = json!({"id": "7", "version": version, "name": "Another"});
    shop.run::<EditProduct>(json).await.unwrap();
    work(&mut indexer).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    for (number, page) in (1..).zip(&pages) {
        let ((_, list), was_kept) = cached.get(page).await;
        assert_eq!(was_kept, number != 7, "{page}");
        if number == 7 {
            assert_eq!(list["items"][0]["name"], "Another");
        }
    }
}
