//! Loading categories, markets and translations with products. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::OnceLock;

use catalog::api::{
    AddCategory, AddChannel, AddLanguage, AddMarket, BEFORE_SAVE_PRODUCT,
    BEFORE_SAVE_SPECIAL_VALUES, EditCategory, MoveCategory, PlaceProducts, Product, SetOffers,
    SetSpecialValues, SpecialValues,
};
use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::hook::{Checking, Hook};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, line_problems, shop, shop_with, text};

/// The categories Clothes (1), T-shirts (2) inside it, New (3) and Sale (4), the markets eu and us with
/// the channels eu_web and us_web, and the languages en and fr.
async fn fill(shop: &Shop) {
    for (name, parent) in [
        ("Clothes", None),
        ("T-shirts", Some("1")),
        ("New", None),
        ("Sale", None),
    ] {
        let category = json!({"name": name, "parent": parent});
        shop.run::<AddCategory>(category).await.unwrap();
    }
    for (code, country) in [("eu", "FR"), ("us", "US")] {
        let market = json!({"code": code, "name": code, "currency": "EUR", "countries": [country]});
        let id = shop.run::<AddMarket>(market).await.unwrap().id.to_string();
        let channel = json!({"market": id, "code": format!("{code}_web"), "name": code});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(language).await.unwrap();
    }
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    shop.add_attribute(care).await.unwrap();
}

fn line(key: &str, places: Value) -> Value {
    let mut line = json!({"key": key, "name": "Shirt", "variants": [{"sku": key}]});
    let Value::Object(places) = places else {
        panic!("{places}")
    };
    line.as_object_mut().unwrap().extend(places);
    line
}

fn everything(key: &str) -> Value {
    line(
        key,
        json!({
            "categories": [["clothes ", "T-SHIRTS"], ["New"]],
            "not_in_categories": [["Sale"]],
            "markets": {"eu": "yes", "us": "no"},
            "channels": {"eu_web": "no", "us_web": "default"},
            "special": [
                {"language": "fr", "name": "Chemise", "attributes": {"care": "Froid"}},
                {"market": "eu", "description": "For Europe"},
                {"channel": "us_web", "language": "fr", "name": "Chemise US"},
            ],
        }),
    )
}

/// The products of a category, in their order.
async fn inside(shop: &Shop, category: i64) -> Vec<String> {
    let page = shop.get(&format!("/categories/{category}/products")).await;
    let items = page["items"].as_array().unwrap().iter();
    items.map(|item| text(&item["id"])).collect()
}

async fn offers(db: &PgPool, product: i64) -> Vec<(String, bool)> {
    sqlx::query_as(
        "SELECT code, offered FROM catalog.market_product JOIN catalog.market ON id = market_id
         WHERE product_id = $1
         UNION ALL SELECT code, offered FROM catalog.channel_product
         JOIN catalog.channel ON id = channel_id WHERE product_id = $1 ORDER BY code",
    )
    .bind(product)
    .fetch_all(db)
    .await
    .unwrap()
}

/// Market, channel, language, name, description and care of each place, by place.
async fn special(shop: &Shop, product: i64) -> Vec<Value> {
    let address = format!("/products/{product}/special-values");
    let page = shop.get(&address).await;
    let items = page["items"].as_array().unwrap().iter();
    let show = |item: &Value| {
        let field = |name: &str| item[name].clone();
        let care = item["attributes"]["care"].clone();
        json!([
            field("market"),
            field("channel"),
            field("language"),
            field("name"),
            field("description"),
            care
        ])
    };
    items.map(show).collect()
}

async fn log(db: &PgPool) -> i64 {
    let sql = "SELECT count(*) FROM kernel.change";
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

fn is(result: &str, id: i64) -> (String, i64) {
    (result.to_owned(), id)
}

#[sqlx::test]
async fn a_line_brings_everything(db: PgPool) {
    let shop = shop(&db).await;
    fill(&shop).await;
    for (n, key) in ["a", "b"].iter().enumerate() {
        let id = i64::try_from(n).unwrap() + 1;
        assert_eq!(shop.load_one("erp", everything(key)).await, is("added", id));
        let expected = [
            json!([null, null, "fr", "Chemise", null, "Froid"]),
            json!(["1", null, "en", null, "For Europe", null]),
            json!([null, "us_web", "fr", "Chemise US", null, null]),
        ];
        assert_eq!(special(&shop, id).await, expected);
        let expected = [("eu", true), ("eu_web", false), ("us", false)];
        let expected = expected.map(|(code, offered)| (code.to_owned(), offered));
        assert_eq!(offers(&db, id).await, expected);
        let changes = shop.changes(id).await;
        let expected = [
            "created",
            "categories_changed",
            "categories_changed",
            "offers_changed",
            "offers_changed",
            "offers_changed",
            "values_changed",
            "values_changed",
            "values_changed",
        ];
        assert_eq!(changes, expected);
    }
    for (category, products) in [
        (1, vec![]),
        (2, vec!["1", "2"]),
        (3, vec!["1", "2"]),
        (4, vec![]),
    ] {
        assert_eq!(inside(&shop, category).await, products, "{category}");
        let changes = shop.changes_of("catalog.category", category).await;
        let places = changes
            .iter()
            .filter(|action| *action == "products_changed");
        assert_eq!(places.count(), products.len());
    }

    // Again, also with another line for the product itself.
    let before = log(&db).await;
    assert_eq!(
        shop.load_one("erp", everything("a")).await,
        is("unchanged", 1)
    );
    let mut other = everything("a");
    other["variants"][0]["archived"] = json!(false);
    assert_eq!(shop.load_one("erp", other).await, is("unchanged", 1));
    assert_eq!(log(&db).await, before);
}

/// Each change of staff is noticed, although the version of the product stays the same.
#[sqlx::test]
async fn the_file_wins_for_what_it_contains(db: PgPool) {
    let shop = shop(&db).await;
    fill(&shop).await;
    for key in ["a", "b"] {
        shop.load_one("erp", everything(key)).await;
    }
    let place = async |category: &str, field: &str| {
        let place = json!({"id": category, field: ["1"]});
        shop.run::<PlaceProducts>(place).await.unwrap();
    };
    let state = async || {
        let categories = [inside(&shop, 2).await, inside(&shop, 4).await];
        (categories, offers(&db, 1).await, special(&shop, 1).await)
    };
    let mut wanted = state().await;
    place("2", "remove").await;
    assert_eq!(
        shop.load_one("erp", everything("a")).await,
        is("changed", 1)
    );
    // It is the last one now.
    wanted.0[0].reverse();
    assert_eq!(state().await, wanted);
    place("4", "put").await;
    assert_eq!(
        shop.load_one("erp", everything("a")).await,
        is("changed", 1)
    );
    assert_eq!(state().await, wanted);
    for (place, offered) in [
        (json!({"market": "1"}), "no"),
        (json!({"market": "2"}), "default"),
        (json!({"channel": "us_web"}), "yes"),
    ] {
        let mut set = place;
        set["products"] = json!(["1"]);
        set["offered"] = json!(offered);
        shop.run::<SetOffers>(set).await.unwrap();
        assert_eq!(
            shop.load_one("erp", everything("a")).await,
            is("changed", 1)
        );
        assert_eq!(state().await, wanted);
    }
    let list = shop.get("/products/1/special-values?language=fr").await;
    let version = &list["items"][0]["version"];
    let edit = json!({"id": "1", "language": "fr", "version": version, "name": "Maillot"});
    shop.run::<SetSpecialValues>(edit).await.unwrap();
    assert_eq!(
        shop.load_one("erp", everything("a")).await,
        is("changed", 1)
    );
    assert_eq!(state().await, wanted);

    // What the line does not contain stays.
    place("1", "put").await;
    let edit = json!({"id": "1", "channel": "eu_web", "name": "Outlet"});
    shop.run::<SetSpecialValues>(edit).await.unwrap();
    let before = log(&db).await;
    assert_eq!(
        shop.load_one("erp", everything("a")).await,
        is("unchanged", 1)
    );
    assert_eq!(inside(&shop, 1).await, ["1"]);
    assert_eq!(special(&shop, 1).await.len(), 4);
    let nothing = line("a", json!({}));
    assert_eq!(shop.load_one("erp", nothing).await, is("unchanged", 1));
    assert_eq!(log(&db).await, before);

    // Values can be taken back.
    let empty = json!({"special": [
        {"language": "fr", "name": "", "attributes": {"care": null}}, {"market": "eu", "description": ""},
    ]});
    assert_eq!(
        shop.load_one("erp", line("a", empty)).await,
        is("changed", 1)
    );
    assert_eq!(special(&shop, 1).await.len(), 2);
}

/// A path means another category after a change of the tree.
#[sqlx::test]
async fn a_changed_tree_is_noticed(db: PgPool) {
    let shop = shop(&db).await;
    fill(&shop).await;
    let shirt = || line("a", json!({"categories": [["Clothes", "T-shirts"]]}));
    shop.load_one("erp", shirt()).await;
    let rename = async |id: &str, version: &str, name: &str| {
        let edit = json!({"id": id, "version": version, "name": name});
        shop.run::<EditCategory>(edit).await.unwrap();
    };
    let refused = async || {
        let (results, totals) = shop.load("erp", &[shirt()]).await;
        assert_eq!(totals, [0, 0, 0, 1]);
        let expected = [("categories[0]".to_owned(), "unknown".to_owned())];
        assert_eq!(line_problems(&results[0]), expected);
    };
    rename("1", "1", "Fashion").await;
    refused().await;
    rename("1", "2", "Clothes").await;
    assert_eq!(shop.load_one("erp", shirt()).await, is("unchanged", 1));
    let to_the_top = json!({"id": "2", "position": "first"});
    shop.run::<MoveCategory>(to_the_top).await.unwrap();
    refused().await;
    let new = json!({"name": "T-shirts", "parent": "1"});
    shop.run::<AddCategory>(new).await.unwrap();
    assert_eq!(shop.load_one("erp", shirt()).await, is("changed", 1));
    assert_eq!(
        [inside(&shop, 2).await, inside(&shop, 5).await],
        [["1"], ["1"]]
    );

    // The same name inside another category.
    for (name, parent) in [("Men", None), ("T-shirts", Some("6"))] {
        let category = json!({"name": name, "parent": parent});
        shop.run::<AddCategory>(category).await.unwrap();
    }
    let men = line("b", json!({"categories": [["Men", "T-shirts"]]}));
    assert_eq!(shop.load_one("erp", men).await, is("added", 2));
    assert_eq!(
        [inside(&shop, 5).await, inside(&shop, 7).await],
        [["1"], ["2"]]
    );
}

#[sqlx::test]
async fn mistakes_are_named_together(db: PgPool) {
    let shop = shop(&db).await;
    fill(&shop).await;
    shop.load_one("erp", line("known", json!({"categories": [["New"]]})))
        .await;
    let problem = |field: &str, code: &str| (field.to_owned(), code.to_owned());
    let many = |one: Value| Value::Array(vec![one; 101]);
    let places = |fields: Value| {
        let mut line = line("x", fields);
        line["name"] = json!("");
        line
    };
    for (line, expected) in [
        (
            places(json!({
                "categories": [["T-shirts"], ["New"], [], ["Clothes", "T-shirts", "Red"], ["new"], ["Clothes", ""]],
                "not_in_categories": [["Sale"], ["NEW"], ["Old"]],
                "markets": {"eu": "yes", "eu_web": "yes"}, "channels": {"asia": "no"},
                "special": [
                    {"market": "asia"}, {"channel": "eu", "language": "de"},
                    {"language": "fr"}, {"language": "fr", "name": "Again"}, {"market": "eu"}, {"market": "eu", "language": "en"},
                ],
            })),
            vec![
                problem("name", "required"),
                problem("categories[0]", "unknown"),
                problem("categories[2]", "invalid"),
                problem("categories[3]", "unknown"),
                problem("categories[4]", "repeated"),
                problem("categories[5]", "unknown"),
                problem("not_in_categories[1]", "repeated"),
                problem("not_in_categories[2]", "unknown"),
                problem("markets.eu_web", "unknown"),
                problem("channels.asia", "unknown"),
                problem("special[0].market", "unknown"),
                problem("special[1].channel", "unknown"),
                problem("special[3]", "repeated"),
                problem("special[5]", "repeated"),
            ],
        ),
        (
            line(
                "x",
                json!({
                    "categories": [["New"]], "markets": {"eu": "yes"},
                    "special": [
                        {"language": "fr", "name": "Bien"}, {"language": "de", "name": "Gut"},
                        {"name": "Nowhere"}, {"market": "eu", "channel": "eu_web"},
                        {"market": "eu", "attributes": {"size": "1"}},
                    ],
                }),
            ),
            vec![
                problem("special[1].language", "unknown"),
                problem("special[2].language", "required"),
                problem("special[3].market", "invalid"),
                problem("special[4].attributes.size", "unknown"),
            ],
        ),
        (
            line(
                "x",
                json!({"categories": many(json!(["New"])), "special": many(json!({"language": "fr"}))}),
            ),
            vec![
                problem("categories", "too_many"),
                problem("special", "too_many"),
            ],
        ),
    ] {
        let before = log(&db).await;
        let (results, totals) = shop.load("erp", &[line]).await;
        assert_eq!(totals, [0, 0, 0, 1], "{results:?}");
        let mut found = line_problems(&results[0]);
        found.sort();
        let mut expected = expected;
        expected.sort();
        assert_eq!(found, expected);
        // Nothing of the line is saved.
        assert_eq!(log(&db).await, before);
        assert_eq!(inside(&shop, 3).await, ["1"]);
    }
    // Wrong kinds of fields.
    for wrong in [
        json!({"categories": ["New"]}),
        json!({"markets": {"eu": true}}),
        json!({"special": [{"lang": "fr"}]}),
    ] {
        let (_, totals) = shop.load("erp", &[line("x", wrong.clone())]).await;
        assert_eq!(totals, [0, 0, 0, 1], "{wrong}");
    }
}

struct Strict;

impl Module for Strict {
    fn name(&self) -> &'static str {
        "strict"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_SPECIAL_VALUES, is_polite)]
    }
}

async fn is_polite(checking: Checking<'_, SpecialValues>) -> Result<(), CommandError> {
    let mut problems = Problems::default();
    let is_rude = checking.input.name.as_deref() == Some("Rude");
    problems.check(!is_rude, "name", "rude", "Choose another name");
    problems.into_result()
}

#[sqlx::test]
async fn other_modules_check_the_values_too(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Strict)]).await;
    fill(&shop).await;
    let rude = line(
        "a",
        json!({"special": [{"market": "eu"}, {"language": "fr", "name": "Rude"}]}),
    );
    let (results, _) = shop.load("erp", &[rude]).await;
    let found = line_problems(&results[0]);
    assert_eq!(found, [("special[1].name".to_owned(), "rude".to_owned())]);
    let count = "SELECT count(*) FROM catalog.product";
    let products: i64 = sqlx::query_scalar(count).fetch_one(&db).await.unwrap();
    assert_eq!(products, 0);
}

/// Changes the shop on another connection while a line is being saved.
struct Meanwhile;

static MEANWHILE: OnceLock<(PgPool, std::sync::Mutex<Option<&'static str>>)> = OnceLock::new();

impl Module for Meanwhile {
    fn name(&self) -> &'static str {
        "meanwhile"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_PRODUCT, change)]
    }
}

async fn change(_: Checking<'_, Product>) -> Result<(), CommandError> {
    let (db, next) = MEANWHILE.get().unwrap();
    let sql = next.lock().unwrap().take();
    if let Some(sql) = sql {
        sqlx::raw_sql(sql).execute(db).await.unwrap();
    }
    Ok(())
}

/// The line had nothing to do for these places when it looked, so it has not locked them.
#[sqlx::test]
async fn a_change_during_a_load_is_noticed(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Meanwhile)]).await;
    let (_, next) = MEANWHILE.get_or_init(|| (db.clone(), std::sync::Mutex::new(None)));
    fill(&shop).await;
    shop.load_one("erp", everything("a")).await;
    let state = async || {
        let categories = [
            inside(&shop, 2).await,
            inside(&shop, 3).await,
            inside(&shop, 4).await,
        ];
        (categories, offers(&db, 1).await)
    };
    let wanted = state().await;
    let named = |n: usize| {
        let mut line = everything("a");
        line["name"] = json!(format!("Shirt {n}"));
        line
    };
    for (n, sql) in [
        "DELETE FROM catalog.category_product WHERE category_id = 3",
        "INSERT INTO catalog.category_product VALUES (4, 1, 1)",
    ]
    .into_iter()
    .enumerate()
    {
        *next.lock().unwrap() = Some(sql);
        assert_eq!(
            shop.load_one("erp", named(n)).await,
            is("changed", 1),
            "{sql}"
        );
        assert!(next.lock().unwrap().is_none());
        assert_eq!(state().await, wanted, "{sql}");
        assert_eq!(shop.load_one("erp", named(n)).await, is("unchanged", 1));
    }
    // Now the path means nothing any more.
    *next.lock().unwrap() =
        Some("UPDATE catalog.category SET name = 'Old', version = 2 WHERE id = 3");
    let (results, _) = shop.load("erp", &[named(9)]).await;
    let expected = [("categories[1]".to_owned(), "unknown".to_owned())];
    assert_eq!(line_problems(&results[0]), expected);
}
