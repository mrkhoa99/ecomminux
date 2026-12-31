//! One product for shoppers. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{CreateProduct, EditAttribute, EditChannel, SetOffers};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, active, open_shop, product, ready};

async fn open(shop: &Shop, id: i64) -> (u16, Value) {
    let address = format!("/search/products/{id}?channel=web");
    shop.get(None, &address).await
}

async fn mug(shop: &Shop) -> i64 {
    let json = json!({"name": "Mug", "attributes": {"width": "8", "margin": "40"}, "variants": [
        {"sku": "MUG-S", "values": {"Size": "S"}, "attributes": {"weight": "200"}},
        {"sku": "MUG-L", "values": {"Size": "L"}}],
        "options": [{"name": "Size", "values": ["S", "L"]}]});
    active(shop, json).await
}

#[sqlx::test]
async fn a_shopper_opens_a_product(db: PgPool) {
    let shop = open_shop(&db).await;
    let id = mug(&shop).await;
    shop.price(1, "MUG-S", Some("9.00")).await;
    ready(&shop).await;
    let (status, answer) = open(&shop, id).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        (&answer["id"], &answer["name"]),
        (&json!(id.to_string()), &json!("Mug"))
    );
    // The private one is not there, also not its name.
    assert_eq!(answer["attributes"].as_object().unwrap().len(), 1);
    assert!(answer["attributes"]["width"].is_string());
    assert!(!answer.to_string().contains("margin"));
    let variants = answer["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 2);
    let [small, large] = [&variants[0], &variants[1]];
    assert_eq!(
        (&small["sku"], &small["options"]),
        (&json!("MUG-S"), &json!({"Size": "S"}))
    );
    assert_eq!(small["price"], json!({"amount": "9.00", "currency": "EUR"}));
    assert!(small["attributes"]["weight"].is_string());
    assert_eq!(
        (&large["sku"], &large["price"]),
        (&json!("MUG-L"), &Value::Null)
    );
    let variant = "SELECT id FROM catalog.variant WHERE sku = 'MUG-S'";
    assert_eq!(small["id"], json!(shop.number(variant).await.to_string()));
}

#[sqlx::test]
async fn an_attribute_becomes_private(db: PgPool) {
    let shop = open_shop(&db).await;
    let id = mug(&shop).await;
    ready(&shop).await;
    let width = "SELECT id FROM catalog.attribute WHERE code = 'width'";
    let width = shop.number(width).await.to_string();
    let edit = json!({"id": width, "version": "1", "public": false});
    shop.run::<EditAttribute>(edit).await.unwrap();
    // The index does not know it yet.
    assert_eq!(open(&shop, id).await.1["attributes"], json!({}));
}

#[sqlx::test]
async fn what_the_channel_does_not_sell_is_unknown(db: PgPool) {
    let shop = open_shop(&db).await;
    let id = mug(&shop).await;
    let lamp = product(&shop, "Lamp", json!({})).await;
    let draft = json!({"name": "Draft", "variants": [{"sku": "DRAFT"}]});
    let draft = shop.run::<CreateProduct>(draft).await.unwrap().id;
    let no = json!({"channel": "web", "products": [lamp.to_string()], "offered": "no"});
    shop.run::<SetOffers>(no).await.unwrap();
    ready(&shop).await;
    let unknown = open(&shop, 999).await;
    assert_eq!(unknown.0, 404);
    assert_eq!(open(&shop, lamp).await, unknown);
    assert_eq!(open(&shop, draft).await, unknown);
    assert_eq!(open(&shop, id).await.0, 200);
    let close = json!({"channel": "web", "version": "1", "open": false});
    shop.run::<EditChannel>(close).await.unwrap();
    assert_eq!(open(&shop, id).await.0, 404);
}
