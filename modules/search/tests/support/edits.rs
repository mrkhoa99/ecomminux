//! Random edits of a shop.

use std::collections::BTreeSet;

use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, DeleteCategory,
    EditAttribute, EditCategory, EditMarket, EditProduct, MoveCategory, PlaceProducts,
    RemoveLanguage, SetOffers, SetProductState, SetSpecialValues,
};
use ecomminux_kernel::command::{Command, CommandError};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;

use super::{Random, Shop, TEST, shop};

pub(crate) const PRODUCTS: u64 = 40;
pub(crate) const CATEGORIES: u64 = 14;
pub(crate) const CODES: [&str; 3] = ["en", "fr", "de"];

/// Many commands are refused, because the record is not there, or somebody else was faster.
pub(crate) async fn change<C: Command + DeserializeOwned>(shop: &Shop, json: Value) -> bool {
    match shop.run::<C>(json.clone()).await {
        Ok(_) => true,
        Err(CommandError::Internal(error)) => panic!("{json}: {error:?}"),
        Err(_) => false,
    }
}

pub(crate) async fn version(shop: &Shop, sql: String) -> Option<String> {
    shop.texts(&sql).await.pop()
}

/// One random command. Was it accepted?
pub(crate) async fn change_something(shop: &Shop, random: &mut Random) -> bool {
    let of = |table: &str, id: &str| {
        format!("SELECT version::text FROM catalog.{table} WHERE id = {id}")
    };
    match random.below(20) {
        0..=2 => {
            let sku = random.below(1 << 40).to_string();
            let small = json!({"sku": sku, "values": {"Size": "S"}, "attributes": {"wide": "1"}});
            let large = json!({"sku": format!("{sku}-L"), "values": {"Size": "L"}});
            let product = json!({
                "name": format!("P{sku}"), "variants": [small, large],
                "options": [{"name": "Size", "values": ["S", "L"]}],
                "attributes": {"colour": "Red", "origin": "France"},
            });
            change::<CreateProduct>(shop, product).await
        }
        3..=5 => {
            let id = random.id(PRODUCTS);
            let version = version(shop, of("product", &id)).await;
            let state = random.one_of(&["active", "active", "active", "draft", "archived"]);
            let json = json!({"id": id, "version": version, "state": state});
            change::<SetProductState>(shop, json).await
        }
        6..=7 => {
            let id = random.id(PRODUCTS);
            let mut json = json!({"id": id, "version": version(shop, of("product", &id)).await});
            if random.chance(2) {
                json["name"] = json!(format!("N{}", random.below(1000)));
                json["attributes"] = json!({"colour": random.one_of(&["Red", "Blue"])});
            } else {
                let variants = "SELECT id::text FROM catalog.variant WHERE product_id =";
                let Some(variant) = version(shop, format!("{variants} {id} ORDER BY id")).await
                else {
                    return false;
                };
                json["variants"] = json!([{"id": variant, "archived": random.chance(2)}]);
            }
            change::<EditProduct>(shop, json).await
        }
        8..=9 => {
            let place = random.one_of(&["market", "channel"]);
            let products: BTreeSet<_> = (0..3).map(|_| random.id(PRODUCTS)).collect();
            let offered = random.one_of(&["yes", "no", "default"]);
            let mut json = json!({"products": products, "offered": offered});
            json[place] = json!(random.id(3));
            change::<SetOffers>(shop, json).await
        }
        10..=12 => {
            let id = random.id(PRODUCTS);
            let (mut json, mut sql) = (json!({"id": id}), String::new());
            for (field, most) in [("market", 2), ("channel", 4)] {
                let value = random.chance(2).then(|| random.id(most));
                let is_free = json.get("market").is_none();
                sql += &match value.filter(|_| is_free) {
                    Some(value) => {
                        json[field] = json!(value);
                        format!(" AND {field}_id = {value}")
                    }
                    None => format!(" AND {field}_id IS NULL"),
                };
            }
            // `en` is the main one.
            sql += " AND language_id IS NOT DISTINCT FROM (SELECT id FROM catalog.language";
            let code = random.one_of(&CODES);
            json["language"] = json!(code);
            sql += &format!(" WHERE NOT main AND code = '{code}')");
            let start = "SELECT version::text FROM catalog.special_value WHERE product_id =";
            json["version"] = json!(version(shop, format!("{start} {id}{sql}")).await);
            json["name"] = json!(random.one_of(&["", "Special", "Other"]));
            if random.chance(2) {
                json["attributes"] = json!({"colour": random.one_of(&["Green", "Black"])});
            } else if random.chance(2) {
                json["attributes"] = json!({"colour": null, "origin": "Peru"});
            }
            change::<SetSpecialValues>(shop, json).await
        }
        13 => {
            let name = random.below(1000).to_string();
            let parent = random.chance(2).then(|| random.id(CATEGORIES));
            let json = json!({"name": name, "parent": parent, "visible": !random.chance(4)});
            let count = "SELECT count(*) FROM catalog.category";
            let has_room = shop.number(count).await < 8;
            has_room && change::<AddCategory>(shop, json).await
        }
        14 => {
            let id = random.id(CATEGORIES);
            let version = version(shop, of("category", &id)).await;
            let json = json!({"id": id, "version": version, "visible": !random.chance(3)});
            change::<EditCategory>(shop, json).await
        }
        15 => {
            let parent = random.chance(2).then(|| random.id(CATEGORIES));
            let json = json!({"id": random.id(CATEGORIES), "parent": parent, "position": "first"});
            change::<MoveCategory>(shop, json).await
        }
        16 => {
            let json = json!({"id": random.id(CATEGORIES)});
            random.chance(3) && change::<DeleteCategory>(shop, json).await
        }
        17..=18 => {
            let products: BTreeSet<_> = (0..3).map(|_| random.id(PRODUCTS)).collect();
            let mut json = json!({"id": random.id(CATEGORIES)});
            if random.chance(3) {
                json["remove"] = json!(products);
            } else {
                json["put"] = json!(products);
                json["position"] = json!(random.one_of(&["first", "last"]));
            }
            change::<PlaceProducts>(shop, json).await
        }
        _ => change_the_shop(shop, random).await,
    }
}

/// Something that concerns many products.
async fn change_the_shop(shop: &Shop, random: &mut Random) -> bool {
    let of = |table: &str, id: &str| {
        format!("SELECT version::text FROM catalog.{table} WHERE id = {id}")
    };
    match random.below(6) {
        0 => {
            let id = random.id(2);
            let version = version(shop, of("market", &id)).await;
            let json = json!({"id": id, "version": version, "offers_all": random.chance(2)});
            change::<EditMarket>(shop, json).await
        }
        1 => {
            let code = random.one_of(&["one", "two", "three", "four"]);
            let json = json!({"market": random.id(2), "code": code, "name": code});
            change::<AddChannel>(shop, json).await
        }
        2 => {
            let code = random.one_of(&CODES);
            change::<AddLanguage>(shop, json!({"code": code, "name": code})).await
        }
        3 => change::<RemoveLanguage>(shop, json!({"id": random.id(8)})).await,
        n => {
            let id = random.id(3);
            let field = if n == 4 { "public" } else { "archived" };
            let version = version(shop, of("attribute", &id)).await;
            let json = json!({"id": id, "version": version, field: random.chance(2)});
            change::<EditAttribute>(shop, json).await
        }
    }
}

pub(crate) async fn start(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    for (code, country) in [("eu", "FR"), ("us", "US")] {
        let market = json!({"code": code, "name": code, "currency": "EUR", "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    shop.run::<AddLanguage>(json!({"code": "en", "name": "en"}))
        .await
        .unwrap();
    for (code, owner, public) in [
        ("colour", "product", true),
        ("origin", "product", false),
        ("wide", "variant", true),
    ] {
        let json = json!({
            "code": code, "name": code, "owner": owner, "kind": "text", "public": public,
        });
        shop.run::<AddAttribute>(json).await.unwrap();
    }
    shop
}

/// A rebuild may begin at once.
pub(crate) async fn allow_rebuild(shop: &Shop) {
    shop.sql(
        "UPDATE kernel.index_state SET switched_at = now() - interval '1 hour'
              WHERE slot IS NOT NULL",
    )
    .await;
    let rebuild = shop.database.rebuild_index(&TEST, "search.products");
    rebuild.await.unwrap();
}
