//! Changes in the catalog, and what the product index has afterwards. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, DeleteCategory,
    EditAttribute, EditCategory, EditChannel, EditMarket, EditProduct, MoveCategory, PlaceProducts,
    RemoveLanguage, SetOffers, SetProductState, SetSpecialValues,
};
use ecomminux_kernel::index::Indexer;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, shop, work};

const LOOKS: &str = "SELECT concat_ws(' ', product_id, channel_id, nullif(language, ''), name,
        nullif(attributes, '{}'))
    FROM search.product WHERE slot = (SELECT slot FROM kernel.index_state)
    ORDER BY product_id, channel_id, language";
const VARIANTS: &str = "SELECT concat_ws(' ', product_id, sku, options, nullif(attributes, '{}'))
    FROM search.variant WHERE slot = (SELECT slot FROM kernel.index_state) ORDER BY id";
const CATEGORIES: &str = "SELECT concat_ws(' ', product_id, category_id, place IS NOT NULL)
    FROM search.product_category WHERE slot = (SELECT slot FROM kernel.index_state)
    ORDER BY product_id, category_id";

/// Two active products with one variant each, in a market that offers everything in two channels. The
/// attributes `material` (public) and `margin` are for products.
async fn small_shop(db: &PgPool) -> (Shop, Box<Indexer>) {
    let shop = shop(db).await;
    let market = json!({"code": "eu", "name": "EU", "currency": "EUR", "countries": ["FR"]});
    shop.run::<AddMarket>(market).await.unwrap();
    for code in ["web", "app"] {
        let channel = json!({"market": "1", "code": code, "name": code});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    for (code, public) in [("material", true), ("margin", false)] {
        let attribute = json!({
            "code": code, "name": code, "owner": "product", "kind": "text", "public": public,
        });
        shop.run::<AddAttribute>(attribute).await.unwrap();
    }
    for name in ["Sofa", "Lamp"] {
        let product = json!({
            "name": name, "variants": [{"sku": name}],
            "attributes": {"material": "Wood", "margin": "40"},
        });
        let id = shop.run::<CreateProduct>(product).await.unwrap().id;
        state(&shop, id, "active").await;
    }
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    (shop, indexer)
}

async fn version(shop: &Shop, table: &str, id: i64) -> String {
    let sql = format!("SELECT version::text FROM catalog.{table} WHERE id = {id}");
    shop.texts(&sql).await.remove(0)
}

async fn state(shop: &Shop, id: i64, state: &str) {
    let version = version(shop, "product", id).await;
    let json = json!({"id": id.to_string(), "version": version, "state": state});
    shop.run::<SetProductState>(json).await.unwrap();
}

async fn edit(shop: &Shop, id: i64, mut json: Value) {
    json["id"] = json!(id.to_string());
    json["version"] = json!(version(shop, "product", id).await);
    shop.run::<EditProduct>(json).await.unwrap();
}

#[sqlx::test]
async fn an_edit_is_in_the_index(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    let wood = r#"{"material": "Wood"}"#;
    let both = |id: i64, name: &str, values: &str| {
        [1, 2].map(|channel| format!("{id} {channel} {name} {values}"))
    };
    let lamp = both(2, "Lamp", wood);
    assert_eq!(
        shop.texts(LOOKS).await,
        [both(1, "Sofa", wood), lamp.clone()].concat()
    );
    assert_eq!(shop.texts(VARIANTS).await, ["1 Sofa {}", "2 Lamp {}"]);
    assert!(shop.texts(CATEGORIES).await.is_empty());

    let json = json!({"name": "Couch", "attributes": {"material": "Oak"}});
    edit(&shop, 1, json).await;
    work(&mut indexer).await;
    let couch = both(1, "Couch", r#"{"material": "Oak"}"#);
    assert_eq!(shop.texts(LOOKS).await, [couch, lamp.clone()].concat());

    // Only in one channel, with its own name there.
    let offers = json!({"channel": "app", "products": ["1"], "offered": "no"});
    shop.run::<SetOffers>(offers).await.unwrap();
    let special = json!({"id": "1", "channel": "web", "name": "Settee"});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    work(&mut indexer).await;
    let settee = vec![r#"1 1 Settee {"material": "Oak"}"#.to_owned()];
    assert_eq!(
        shop.texts(LOOKS).await,
        [settee, lamp.clone().to_vec()].concat()
    );

    for (away, back) in [("archived", "draft"), ("draft", "active")] {
        state(&shop, 1, away).await;
        work(&mut indexer).await;
        assert_eq!(shop.texts(LOOKS).await, lamp, "{away}");
        assert_eq!(shop.texts(VARIANTS).await, ["2 Lamp {}"]);
        state(&shop, 1, back).await;
    }
    work(&mut indexer).await;
    assert_eq!(shop.texts(LOOKS).await.len(), 3);
}

#[sqlx::test]
async fn variants_that_nobody_can_buy_are_not_there(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    let size = json!({"code": "chest", "name": "Chest", "owner": "variant", "kind": "text", "public": true});
    shop.run::<AddAttribute>(size).await.unwrap();
    let cost = json!({"code": "cost", "name": "Cost", "owner": "variant", "kind": "text"});
    shop.run::<AddAttribute>(cost).await.unwrap();
    let shirt = json!({
        "name": "Shirt", "options": [{"name": "Size", "values": ["S", "M"]}],
        "variants": [
            {"sku": "S", "values": {"Size": "S"}, "attributes": {"chest": "90", "cost": "5"}},
            {"sku": "M", "values": {"Size": "M"}},
        ],
    });
    let id = shop.run::<CreateProduct>(shirt).await.unwrap().id;
    state(&shop, id, "active").await;
    work(&mut indexer).await;
    let of_shirt = format!("SELECT * FROM ({VARIANTS}) t WHERE concat_ws LIKE '{id} %'");
    let small = format!(r#"{id} S {{"Size": "S"}} {{"chest": "90"}}"#);
    let medium = format!(r#"{id} M {{"Size": "M"}}"#);
    assert_eq!(shop.texts(&of_shirt).await, [small.clone(), medium]);

    let medium = shop
        .number("SELECT id FROM catalog.variant WHERE sku = 'M'")
        .await;
    let archive = json!({"variants": [{"id": medium.to_string(), "archived": true}]});
    edit(&shop, id, archive).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(&of_shirt).await, [small]);

    // The module with this delivery kind is not in the project any more.
    shop.sql("UPDATE catalog.variant SET delivery = 'drone' WHERE sku = 'S'")
        .await;
    edit(&shop, id, json!({"name": "T-shirt"})).await;
    work(&mut indexer).await;
    assert!(shop.texts(&of_shirt).await.is_empty());
    assert_eq!(shop.texts(LOOKS).await.len(), 4);
}

/// The name of a new category.
async fn category(shop: &Shop, name: &str, parent: Option<i64>) -> i64 {
    let parent = parent.map(|id| id.to_string());
    let json = json!({"name": name, "parent": parent, "visible": true});
    shop.run::<AddCategory>(json).await.unwrap().id
}

async fn place(shop: &Shop, category: i64, json: Value) {
    let mut json = json;
    json["id"] = json!(category.to_string());
    shop.run::<PlaceProducts>(json).await.unwrap();
}

#[sqlx::test]
async fn products_follow_their_categories(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    let home = category(&shop, "Home", None).await;
    let sofas = category(&shop, "Sofas", Some(home)).await;
    let sale = category(&shop, "Sale", None).await;
    place(&shop, sofas, json!({"put": ["1"]})).await;
    place(&shop, home, json!({"put": ["2"]})).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["1 1 f", "1 2 t", "2 1 t"]);

    // In both, and a hidden category does not lead up.
    place(&shop, home, json!({"put": ["1"]})).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["1 1 t", "1 2 t", "2 1 t"]);
    place(&shop, home, json!({"remove": ["1"]})).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["1 1 f", "1 2 t", "2 1 t"]);
    let show = async |id: i64, visible: bool| {
        let version = version(&shop, "category", id).await;
        let json = json!({"id": id.to_string(), "version": version, "visible": visible});
        shop.run::<EditCategory>(json).await.unwrap();
    };
    show(sofas, false).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["2 1 t"]);
    show(sofas, true).await;
    show(home, false).await;
    work(&mut indexer).await;
    assert!(shop.texts(CATEGORIES).await.is_empty());
    show(home, true).await;

    let into = json!({"id": sofas.to_string(), "parent": sale.to_string()});
    shop.run::<MoveCategory>(into).await.unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["1 2 t", "1 3 f", "2 1 t"]);
    let delete = json!({"id": sofas.to_string()});
    shop.run::<DeleteCategory>(delete).await.unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(CATEGORIES).await, ["2 1 t"]);
}

/// Staff put a product between two others that have no room between them.
#[sqlx::test]
async fn places_stay_the_same_as_in_the_catalog(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    for name in ["Chair", "Table"] {
        let product = json!({"name": name, "variants": [{"sku": name}]});
        let id = shop.run::<CreateProduct>(product).await.unwrap().id;
        state(&shop, id, "active").await;
    }
    let home = category(&shop, "Home", None).await;
    place(&shop, home, json!({"put": ["1", "2", "3"]})).await;
    shop.sql("UPDATE catalog.category_product SET place = product_id")
        .await;
    // The index has seen the products, but not their new places.
    work(&mut indexer).await;
    place(&shop, home, json!({"put": ["4"], "after": "1"})).await;
    work(&mut indexer).await;
    let places = "SELECT product_id || ' ' || place FROM";
    let own = format!("{places} catalog.category_product ORDER BY place");
    let indexed = format!(
        "{places} search.product_category WHERE slot = (SELECT slot FROM kernel.index_state)
         ORDER BY place"
    );
    let own = shop.texts(&own).await;
    assert_eq!(shop.texts(&indexed).await, own);
    assert!(own[1].starts_with("4 "), "{own:?}");
}

#[sqlx::test]
async fn a_category_that_is_deleted_during_a_rebuild(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    let home = category(&shop, "Home", None).await;
    shop.sql("UPDATE kernel.index_state SET switched_at = now() - interval '1 hour'")
        .await;
    let database = &shop.database;
    let rebuild = database.rebuild_index(&support::TEST, "search.products");
    rebuild.await.unwrap();
    indexer.step().await.unwrap();
    // The rebuild has written the product 1 already, with a category that the old place does not have.
    shop.sql("UPDATE kernel.index_state SET after_id = 1").await;
    place(&shop, home, json!({"put": ["1"]})).await;
    let write = "INSERT INTO search.product_category VALUES (1, 1, 1, 1)";
    assert_eq!(shop.slot().await, 0);
    shop.sql(write).await;
    shop.run::<DeleteCategory>(json!({"id": home.to_string()}))
        .await
        .unwrap();
    shop.sql("DELETE FROM kernel.change WHERE kind = 'catalog.product'")
        .await;
    work(&mut indexer).await;
    assert_eq!(shop.slot().await, 1);
    assert!(shop.texts(CATEGORIES).await.is_empty());
    // Some may still read the old place, so it stays whole.
    let looks = "SELECT count(*) FROM search.product WHERE slot = 0";
    assert_eq!(shop.number(looks).await, 4);
    let variants = "SELECT count(*) FROM search.variant WHERE slot = 0";
    assert_eq!(shop.number(variants).await, 2);
}

#[sqlx::test]
async fn new_shops_get_their_products(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    // Closed, and in the index already.
    let market = json!({
        "code": "us", "name": "US", "currency": "USD", "countries": ["US"], "offers_all": false,
    });
    shop.run::<AddMarket>(market).await.unwrap();
    let channel = json!({"market": "2", "code": "us_web", "name": "US"});
    shop.run::<AddChannel>(channel).await.unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(LOOKS).await.len(), 4);
    let old = version(&shop, "market", 2).await;
    let offer = json!({"id": "2", "version": old, "offers_all": true});
    shop.run::<EditMarket>(offer).await.unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(LOOKS).await.len(), 6);
    let channel = json!({"market": "2", "code": "us_app", "name": "US"});
    shop.run::<AddChannel>(channel).await.unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(LOOKS).await.len(), 8);

    for (code, count) in [("en", 8), ("fr", 16)] {
        let language = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(language).await.unwrap();
        work(&mut indexer).await;
        assert_eq!(shop.texts(LOOKS).await.len(), count, "{code}");
    }
    let special = json!({"id": "1", "language": "fr", "name": "Canapé"});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    work(&mut indexer).await;
    let looks = shop.texts(LOOKS).await;
    assert_eq!(
        looks[..2],
        [
            r#"1 1 en Sofa {"material": "Wood"}"#,
            r#"1 1 fr Canapé {"material": "Wood"}"#
        ]
    );
    let version = version(&shop, "special_value", 1).await;
    let special = json!({"id": "1", "language": "fr", "name": "", "version": version});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    shop.run::<RemoveLanguage>(json!({"id": "2"}))
        .await
        .unwrap();
    work(&mut indexer).await;
    assert_eq!(shop.texts(LOOKS).await.len(), 8);
}

#[sqlx::test]
async fn only_public_values_are_there(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    // A value of a market too.
    let special = json!({"id": "2", "market": "1", "attributes": {"margin": "35"}});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    work(&mut indexer).await;
    let edit = async |id: i64, change: Value| {
        let mut json = change;
        json["id"] = json!(id.to_string());
        json["version"] = json!(version(&shop, "attribute", id).await);
        shop.run::<EditAttribute>(json).await.unwrap();
    };
    let values = async || {
        let looks = shop.texts(LOOKS).await;
        looks[0].split_once(" Sofa").unwrap().1.trim().to_owned()
    };
    assert!(!shop.content(None).await.concat().contains("margin"));
    edit(2, json!({"public": true})).await;
    work(&mut indexer).await;
    assert_eq!(values().await, r#"{"margin": "40", "material": "Wood"}"#);
    assert!(shop.texts(LOOKS).await[3].contains(r#""margin": "35""#));
    edit(1, json!({"archived": true})).await;
    work(&mut indexer).await;
    assert_eq!(values().await, r#"{"margin": "40"}"#);
    edit(1, json!({"archived": false})).await;
    edit(2, json!({"public": false})).await;
    work(&mut indexer).await;
    assert_eq!(values().await, r#"{"material": "Wood"}"#);
    assert!(!shop.content(None).await.concat().contains("margin"));
}

/// Only a special value, or only a variant, has the attribute.
#[sqlx::test]
async fn an_attribute_becomes_public(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    for (code, owner) in [("fit", "product"), ("chest", "variant")] {
        let attribute = json!({"code": code, "name": code, "owner": owner, "kind": "text"});
        shop.run::<AddAttribute>(attribute).await.unwrap();
    }
    let special = json!({"id": "1", "channel": "web", "attributes": {"fit": "Wide"}});
    shop.run::<SetSpecialValues>(special).await.unwrap();
    let shirt = json!({"name": "Shirt", "variants": [{"sku": "S", "attributes": {"chest": "90"}}]});
    let id = shop.run::<CreateProduct>(shirt).await.unwrap().id;
    state(&shop, id, "active").await;
    work(&mut indexer).await;
    let content = shop.content(None).await.concat();
    assert!(!content.contains("fit") && !content.contains("chest"));
    for (code, value) in [("fit", "Wide"), ("chest", "90")] {
        let sql = format!("SELECT id FROM catalog.attribute WHERE code = '{code}'");
        let id = shop.number(&sql).await.to_string();
        let public = json!({"id": id, "version": "1", "public": true});
        shop.run::<EditAttribute>(public).await.unwrap();
        work(&mut indexer).await;
        let expected = format!(r#""{code}": "{value}""#);
        assert!(shop.content(None).await.concat().contains(&expected));
    }
}

/// Nobody can see these changes in a shop.
#[sqlx::test]
async fn some_changes_cause_no_work(db: PgPool) {
    let (shop, mut indexer) = small_shop(&db).await;
    let home = category(&shop, "Home", None).await;
    let other = category(&shop, "Other", None).await;
    place(&shop, home, json!({"put": ["1", "2"]})).await;
    shop.run::<AddLanguage>(json!({"code": "en", "name": "English"}))
        .await
        .unwrap();
    work(&mut indexer).await;
    // Which transaction wrote each row.
    let rows = "SELECT xmin::text FROM search.product ORDER BY slot, product_id, channel_id";
    let before = shop.texts(rows).await;

    let name = json!({"id": home.to_string(), "version": "1", "name": "House"});
    shop.run::<EditCategory>(name).await.unwrap();
    let first = json!({"id": other.to_string(), "position": "first"});
    shop.run::<MoveCategory>(first).await.unwrap();
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await.unwrap();
    let open = json!({"channel": "web", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
    let name = json!({"id": "1", "version": "1", "name": "Fabric"});
    shop.run::<EditAttribute>(name).await.unwrap();
    shop.sql(
        "INSERT INTO kernel.change (kind, record_id, action) VALUES
             ('catalog.product', 1, 'images_changed'), ('catalog.product', 1, 'image_copies_made')",
    )
    .await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(rows).await, before);
}
