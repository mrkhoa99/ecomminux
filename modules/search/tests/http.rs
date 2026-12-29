//! The product index over HTTP. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, PlaceProducts, SetProductState,
    SetSpecialValues,
};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{shop, work};

#[sqlx::test]
async fn staff_see_what_the_index_has(db: PgPool) {
    let shop = shop(&db).await;
    let key = shop.app("catalog.view").await;
    let address = "/admin/search/products/1";
    let (status, _) = shop.get(Some(&key), address).await;
    assert_eq!(status, 503);
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let (status, answer) = shop.get(Some(&key), address).await;
    assert_eq!((status, &answer["code"]), (404, &json!("not_found")));

    let market = json!({"code": "eu", "name": "EU", "currency": "EUR", "countries": ["FR"]});
    shop.run::<AddMarket>(market).await.unwrap();
    let channel = json!({"market": "1", "code": "web", "name": "Web"});
    shop.run::<AddChannel>(channel).await.unwrap();
    shop.run::<AddCategory>(json!({"name": "Home", "visible": true}))
        .await
        .unwrap();
    let inside = json!({"name": "Sofas", "parent": "1", "visible": true});
    shop.run::<AddCategory>(inside).await.unwrap();
    let sofa = json!({
        "name": "Sofa", "options": [{"name": "Colour", "values": ["Red"]}],
        "variants": [{"sku": "SOFA-RED", "values": {"Colour": "Red"}}],
    });
    shop.run::<CreateProduct>(sofa).await.unwrap();
    let active = json!({"id": "1", "version": "1", "state": "active"});
    shop.run::<SetProductState>(active).await.unwrap();
    let put = json!({"id": "2", "put": ["1"]});
    shop.run::<PlaceProducts>(put).await.unwrap();
    work(&mut indexer).await;
    let (status, answer) = shop.get(Some(&key), address).await;
    let place = shop
        .number("SELECT place FROM catalog.category_product")
        .await;
    let variant = shop.number("SELECT id FROM catalog.variant").await;
    let mut expected = json!({
        "id": "1",
        "looks": [{"channel": "web", "language": null, "name": "Sofa", "attributes": {}}],
        "variants": [{
            "id": variant.to_string(), "sku": "SOFA-RED", "options": {"Colour": "Red"},
            "attributes": {},
        }],
        "categories": [{"id": "1", "place": null}, {"id": "2", "place": place.to_string()}],
    });
    assert_eq!((status, &answer), (200, &expected));

    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(language).await.unwrap();
    }
    let special = json!({"id": "1", "language": "fr", "name": "Canapé"});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    work(&mut indexer).await;
    expected["looks"] = json!([
        {"channel": "web", "language": "en", "name": "Sofa", "attributes": {}},
        {"channel": "web", "language": "fr", "name": "Canapé", "attributes": {}},
    ]);
    assert_eq!(shop.get(Some(&key), address).await, (200, expected));

    let other = shop.app("catalog.edit").await;
    assert_eq!(shop.get(Some(&other), address).await.0, 403);
    assert_eq!(shop.get(None, address).await.0, 401);
}
