//! What other modules can do with the catalog. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddLanguage, AddProductType, AttributeValue, BEFORE_SAVE_PRODUCT, BEFORE_SAVE_SPECIAL_VALUES,
    DeliveryKind, Product, SetSpecialValues, Shipped, SpecialValues, State, add_delivery_kind,
    delivery_kinds, variants,
};
use ecomminux_kernel::Module;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{Checking, Hook};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{book, number, problems, shop, shop_with, t_shirt};

struct Barcodes;

impl Module for Barcodes {
    fn name(&self) -> &'static str {
        "barcodes"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_PRODUCT, has_barcodes)]
    }
}

async fn has_barcodes(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    let product = check.input;
    // Everything has its real ID, and is already written.
    assert!(product.id > 0 && product.variants.iter().all(|variant| variant.id > 0));
    let saved: (String, i64) = sqlx::query_as(
        "SELECT p.state, count(*) FROM catalog.product p JOIN catalog.variant v ON v.product_id = p.id
         WHERE p.id = $1 GROUP BY p.id",
    )
    .bind(product.id)
    .fetch_one(check.db().await?)
    .await?;
    assert_eq!(saved.0 == "active", product.state == State::Active);
    assert_eq!(saved.1, i64::try_from(product.variants.len()).unwrap());
    for (n, variant) in product.variants.iter().enumerate() {
        if variant.barcode.is_none() {
            let field = format!("variants[{n}].barcode");
            check.refuse(&field, "required", "Enter a barcode");
        }
    }
    Ok(())
}

struct GiftCards(&'static str);

impl Module for GiftCards {
    fn name(&self) -> &'static str {
        self.0
    }
    fn hooks(&self) -> Vec<Hook> {
        let kind = DeliveryKind::new("gift_card", "A code, sent by email", Shipped::No);
        vec![add_delivery_kind(kind)]
    }
}

#[sqlx::test]
async fn a_module_refuses_products_without_a_barcode(db: PgPool) {
    // These are older than the rule.
    let old = shop(&db).await;
    let [active, draft] = ["OLD-1", "OLD-2"].map(book);
    let active = old.create(active).await.unwrap().id;
    old.set_state(active, "active").await.unwrap();
    let draft = old.create(draft).await.unwrap().id;

    let shop = shop_with(&db, vec![Box::new(Barcodes)]).await;
    let missing = vec![("variants[0].barcode".to_owned(), "required")];
    assert_eq!(problems(shop.create(book("NEW")).await), missing);
    assert_eq!(
        problems(shop.edit(draft, json!({"name": "x"})).await),
        missing
    );
    assert_eq!(problems(shop.set_state(draft, "active").await), missing);
    assert_eq!(shop.list("sku=NEW").await.len(), 0);
    assert_eq!(shop.version(draft).await, 1);

    // They can still be archived and restored, and then get a barcode.
    shop.set_state(active, "archived").await.unwrap();
    shop.set_state(active, "draft").await.unwrap();
    let variant = shop.read(active).await["variants"][0]["id"].clone();
    let edit = json!({"variants": [{"id": variant, "barcode": "123"}]});
    shop.edit(active, edit).await.unwrap();
    shop.set_state(active, "active").await.unwrap();
}

#[sqlx::test]
async fn a_module_adds_a_delivery_kind(db: PgPool) {
    let with = shop_with(&db, vec![Box::new(GiftCards("gift_cards"))]).await;
    let kinds = with.get("/delivery-kinds?limit=2").await;
    assert_eq!(kinds["items"][0]["name"], "shipped");
    assert_eq!(kinds["items"][1]["shipped"], false);
    let next = format!("/delivery-kinds?after={}", support::text(&kinds["next"]));
    let expected = json!({"items": [
        {"name": "gift_card", "description": "A code, sent by email", "shipped": false}
    ], "next": null});
    assert_eq!(with.get(&next).await, expected);

    let mut card = book("CARD");
    card["variants"][0]["delivery"] = json!("gift_card");
    let id = with.create(card.clone()).await.unwrap().id;
    with.set_state(id, "active").await.unwrap();
    assert_eq!(with.read(id).await["variants"][0]["for_sale"], true);

    // The module is removed from the project.
    let without = shop(&db).await;
    let product = without.read(id).await;
    assert_eq!(product["variants"][0]["for_sale"], false);
    assert_eq!(product["variants"][0]["delivery"], "gift_card");
    card["variants"][0]["sku"] = json!("CARD-2");
    let refused = without.create(card).await.unwrap_err();
    let CommandError::Invalid(found) = refused else {
        panic!("{refused:?}")
    };
    let problem = found.iter().next().unwrap();
    assert_eq!(problem.field, "variants[0].delivery");
    assert!(problem.message.contains("gift_card"));
    // The rest can still be edited, and staff can choose another kind.
    without.edit(id, json!({"name": "Card"})).await.unwrap();
    let variant = &product["variants"][0]["id"];
    let edit = json!({"variants": [{"id": variant, "delivery": "virtual"}]});
    without.edit(id, edit).await.unwrap();
    assert_eq!(without.read(id).await["variants"][0]["for_sale"], true);
}

#[sqlx::test]
async fn two_modules_with_the_same_kind_are_noticed(db: PgPool) {
    let twice: Vec<Box<dyn Module>> = vec![Box::new(GiftCards("one")), Box::new(GiftCards("two"))];
    let shop = shop_with(&db, twice).await;
    let error = shop.create(book("B")).await.unwrap_err();
    assert_eq!(error.kind(), "internal");
}

#[sqlx::test]
async fn other_modules_can_ask_about_variants(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(GiftCards("gift_cards"))]).await;
    let mut shirt = t_shirt("TS");
    shirt["variants"][1]["delivery"] = json!("gift_card");
    let shirt = shop.create(shirt).await.unwrap().id;
    let draft = shop.create(book("B")).await.unwrap().id;
    let ids: Vec<_> = {
        let product = shop.read(shirt).await;
        (0..3)
            .map(|n| number(&product["variants"][n]["id"]))
            .collect()
    };
    let archive = json!({"variants": [{"id": ids[2].to_string(), "archived": true}]});
    shop.edit(shirt, archive).await.unwrap();
    shop.set_state(shirt, "active").await.unwrap();
    let book = number(&shop.read(draft).await["variants"][0]["id"]);

    let ask = async |hooks| {
        let kinds = delivery_kinds(hooks).unwrap();
        let ids = [book, 999_999, ids[2], ids[1], ids[0]];
        variants(shop.database.read(), &kinds, &ids).await.unwrap()
    };
    let found = ask(shop.database.hooks()).await;
    let list: Vec<_> = found
        .iter()
        .map(|v| {
            (
                v.product_id,
                &*v.sku,
                v.for_sale,
                v.delivery.unwrap().is_shipped(),
            )
        })
        .collect();
    let expected = [
        (shirt, "ts-s-blue", true, true),
        (shirt, "ts-s-red", true, false),
        (shirt, "ts-m-blue", false, true),
        (draft, "B", false, true),
    ];
    assert_eq!(list, expected);
    let without = support::shop(&db).await;
    let found = ask(without.database.hooks()).await;
    assert_eq!((found[1].for_sale, found[1].delivery), (false, None));
}

struct WoolOnly;

impl Module for WoolOnly {
    fn name(&self) -> &'static str {
        "wool_only"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_PRODUCT, is_wool)]
    }
}

async fn is_wool(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    let wool = AttributeValue::Text("wool".to_owned());
    if check.input.attributes.get("choice") != Some(&wool) {
        check.refuse("attributes.choice", "invalid", "Only wool is allowed");
    }
    Ok(())
}

#[sqlx::test]
async fn a_module_sees_the_values(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(WoolOnly)]).await;
    for attribute in support::each_kind() {
        shop.add_attribute(attribute).await.unwrap();
    }
    let mut product = book("B");
    product["attributes"] = json!({"choice": "cotton"});
    let refused = vec![("attributes.choice".to_owned(), "invalid")];
    assert_eq!(problems(shop.create(product.clone()).await), refused);
    product["attributes"] = json!({"choice": "wool"});
    shop.create(product).await.unwrap();
}

async fn has_a_type(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    if check.input.product_type.is_none() {
        check.refuse("type", "required", "Choose a type");
    }
    Ok(())
}

struct Typed;

impl Module for Typed {
    fn name(&self) -> &'static str {
        "typed"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_PRODUCT, has_a_type)]
    }
}

#[sqlx::test]
async fn a_module_sees_the_type(db: PgPool) {
    let with_cards = shop_with(&db, vec![Box::new(Typed), Box::new(GiftCards("cards"))]).await;
    let cards = json!({"name": "Cards", "delivery": "gift_card"});
    let cards = with_cards.run::<AddProductType>(cards).await.unwrap().id;
    let required = [support::field("type", "required")];
    assert_eq!(problems(with_cards.create(book("A")).await), required);
    let mut card = book("A");
    card["type"] = json!(cards.to_string());
    let id = with_cards.create(card).await.unwrap().id;

    // The module with the delivery kind was removed.
    let without = shop(&db).await;
    without.edit(id, json!({"name": "Card"})).await.unwrap();
    let mut new = book("B");
    new["type"] = json!(cards.to_string());
    assert_eq!(
        problems(without.create(new.clone()).await),
        [support::field("variants[0].delivery", "unknown")]
    );
    new["variants"][0]["delivery"] = json!("shipped");
    without.create(new).await.unwrap();
}

struct NoShouting;

impl Module for NoShouting {
    fn name(&self) -> &'static str {
        "no_shouting"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_SPECIAL_VALUES, is_quiet)]
    }
}

async fn is_quiet(mut check: Checking<'_, SpecialValues>) -> Result<(), CommandError> {
    let values = check.input;
    assert_eq!(
        (values.product, values.market, values.channel),
        (1, None, None)
    );
    assert_eq!(values.language.as_deref(), Some("fr"));
    // Also what this request does not name.
    assert_eq!(values.description.as_deref(), Some("Doux"));
    if values.name.as_ref().is_some_and(|name| name.contains('!')) {
        check.refuse("name", "invalid", "Do not shout");
    }
    Ok(())
}

#[sqlx::test]
async fn a_module_checks_special_values(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(NoShouting)]).await;
    shop.create(book("B")).await.unwrap();
    for code in ["en", "fr"] {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
    let mut json = json!({"id": "1", "language": "fr", "description": "Doux"});
    let saved = shop.run::<SetSpecialValues>(json.clone()).await.unwrap();
    json = json!({"id": "1", "language": "fr", "name": "Livre!"});
    json["version"] = json!(json!(saved.version).to_string());
    let refused = shop.run::<SetSpecialValues>(json.clone()).await;
    assert_eq!(problems(refused), [support::field("name", "invalid")]);
    assert_eq!(shop.changes(1).await, ["created", "values_changed"]);
    json["name"] = json!("Livre");
    shop.run::<SetSpecialValues>(json).await.unwrap();
}
