//! The languages of the shop. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddLanguage, AddMarket, EditLanguage, RemoveLanguage, SavedLanguage, SetSpecialValues,
};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, problems, shop};

async fn add(shop: &Shop, code: &str) -> Result<SavedLanguage, CommandError> {
    let json = json!({"code": code, "name": code});
    shop.run::<AddLanguage>(json).await
}

async fn edit(shop: &Shop, id: i64, mut json: Value) -> Result<SavedLanguage, CommandError> {
    let list = shop.get("/languages").await;
    let own = |l: &&Value| l["id"] == json!(id.to_string());
    let language = list["items"].as_array().unwrap().iter().find(own).unwrap();
    json["id"] = json!(id.to_string());
    json["version"] = language["version"].clone();
    shop.run::<EditLanguage>(json).await
}

async fn remove(shop: &Shop, id: i64) -> Result<i64, CommandError> {
    let json = json!({"id": id.to_string()});
    Ok(shop.run::<RemoveLanguage>(json).await?.id)
}

/// The code of the main language, and all codes.
async fn languages(shop: &Shop) -> (Vec<String>, Vec<String>) {
    let list = shop.get("/languages").await;
    let all = list["items"].as_array().unwrap();
    let codes = |main: bool| {
        let list = all.iter().filter(|l| !main || l["main"] == json!(true));
        list.map(|l| support::text(&l["code"])).collect()
    };
    (codes(true), codes(false))
}

#[sqlx::test]
async fn the_first_language_is_the_main_one(db: PgPool) {
    let shop = shop(&db).await;
    let en = add(&shop, "EN").await.unwrap();
    add(&shop, "pt-br").await.unwrap();
    let list = shop.get("/languages").await;
    let expected = json!({"items": [
        {"id": "1", "version": "1", "code": "en", "name": "EN", "main": true},
        {"id": "2", "version": "1", "code": "pt-BR", "name": "pt-br", "main": false},
    ], "next": null});
    assert_eq!(list, expected);
    let page = shop.get("/languages?limit=1").await;
    let next = format!("/languages?after={}", support::text(&page["next"]));
    assert_eq!(shop.get(&next).await["items"][0]["code"], "pt-BR");
    edit(&shop, en.id, json!({"name": " English "}))
        .await
        .unwrap();
    assert_eq!(shop.get("/languages").await["items"][0]["name"], "English");
    let changes = shop.changes_of("catalog.language", en.id).await;
    assert_eq!(changes, ["created", "edited"]);
}

#[sqlx::test]
async fn wrong_languages_are_refused(db: PgPool) {
    let shop = shop(&db).await;
    let wrong = shop.run::<AddLanguage>(json!({"code": "jp", "name": " "}));
    let expected = [field("code", "invalid"), field("name", "required")];
    assert_eq!(problems(wrong.await), expected);
    add(&shop, "pt-BR").await.unwrap();
    let again = add(&shop, "PT-br").await;
    assert_eq!(problems(again), [field("code", "taken")]);
    let old = json!({"id": "1", "version": "2", "name": "x"});
    let refused = shop.run::<EditLanguage>(old).await.unwrap_err();
    assert_eq!(refused.kind(), "conflict");
    assert_eq!(remove(&shop, 9).await.unwrap_err().kind(), "not_found");
    sqlx::raw_sql(
        "INSERT INTO catalog.language (code, name, main)
         SELECT 'x' || n, 'x', false FROM generate_series(1, 49) n",
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(add(&shop, "fr").await.unwrap_err().kind(), "conflict");
}

#[sqlx::test]
async fn the_main_language_changes_only_without_translations(db: PgPool) {
    let shop = shop(&db).await;
    let product = shop.create(book("B")).await.unwrap().id.to_string();
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR"});
    shop.run::<AddMarket>(market).await.unwrap();
    // This is in the main language, whichever it is.
    let here = json!({"id": product, "market": "1", "name": "Here"});
    shop.run::<SetSpecialValues>(here).await.unwrap();
    let [en, fr] = [add(&shop, "en").await, add(&shop, "fr").await].map(|saved| saved.unwrap().id);

    let none = edit(&shop, en, json!({"main": false})).await;
    assert_eq!(problems(none), [field("main", "required")]);
    // Nothing changes, so there is no new version.
    let same = edit(&shop, fr, json!({"main": false})).await.unwrap();
    assert_eq!(json!(same.version).to_string(), "1");
    edit(&shop, fr, json!({"main": true})).await.unwrap();
    assert_eq!(languages(&shop).await.0, ["fr"]);
    // The old main language has changed too.
    let list = shop.get("/languages").await;
    assert_eq!(list["items"][0]["version"], "2");
    assert_eq!(
        shop.changes_of("catalog.language", en).await,
        ["created", "edited"]
    );
    assert_eq!(
        shop.get("/products/1/special-values").await["items"][0]["language"],
        "fr"
    );
    edit(&shop, en, json!({"main": true})).await.unwrap();

    let bonjour = json!({"id": product, "language": "fr", "name": "Livre"});
    let saved = shop.run::<SetSpecialValues>(bonjour).await.unwrap();
    let refused = edit(&shop, fr, json!({"main": true})).await.unwrap_err();
    let CommandError::Invalid(found) = &refused else {
        panic!("{refused:?}")
    };
    assert!(found.iter().next().unwrap().message.ends_with(": 1"));
    assert_eq!(problems::<()>(Err(refused)), [field("main", "in_use")]);
    assert_eq!(problems(remove(&shop, fr).await), [field("id", "in_use")]);
    assert_eq!(problems(remove(&shop, en).await), [field("id", "in_use")]);

    let version = json!(saved.version).to_string();
    let back = json!({"id": product, "language": "fr", "version": version, "name": ""});
    let saved = shop.run::<SetSpecialValues>(back).await.unwrap();
    assert_eq!(saved.version, None);
    // It is still not possible to have no main language.
    assert_eq!(problems(remove(&shop, en).await), [field("id", "in_use")]);
    remove(&shop, fr).await.unwrap();
    remove(&shop, en).await.unwrap();
    assert_eq!(languages(&shop).await.1.len(), 0);
    assert_eq!(
        shop.changes_of("catalog.language", fr)
            .await
            .last()
            .unwrap(),
        "removed"
    );
    add(&shop, "de").await.unwrap();
    assert_eq!(languages(&shop).await.0, ["de"]);
}

#[sqlx::test]
async fn hidden_values_keep_their_language(db: PgPool) {
    let shop = shop(&db).await;
    let product = shop.create(book("B")).await.unwrap().id.to_string();
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    let care = shop.add_attribute(care).await.unwrap().id;
    add(&shop, "en").await.unwrap();
    let fr = add(&shop, "fr").await.unwrap().id;
    let json = json!({"id": product, "language": "fr", "attributes": {"care": "Laver"}});
    shop.run::<SetSpecialValues>(json).await.unwrap();
    shop.edit_attribute(care, json!({"archived": true}))
        .await
        .unwrap();
    assert_eq!(problems(remove(&shop, fr).await), [field("id", "in_use")]);
}
