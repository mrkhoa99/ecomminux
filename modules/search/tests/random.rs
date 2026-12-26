//! SC-002: after random changes of everything, the index is equal to one that is built from the
//! beginning, and to what the catalog says. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, DeleteCategory,
    EditAttribute, EditCategory, EditMarket, EditProduct, MoveCategory, PlaceProducts,
    RemoveLanguage, SetOffers, SetProductState, SetSpecialValues,
};
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_worker::Worker;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, shop, work};
use tokio::sync::watch;

/// Always the same numbers for the same seed.
struct Random(u64);

impl Random {
    /// From 0 to below `end`.
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }

    fn one_of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[usize::try_from(self.below(all.len() as u64)).unwrap()]
    }

    /// An ID that may exist.
    fn id(&mut self, most: u64) -> String {
        (self.below(most) + 1).to_string()
    }
}

const PRODUCTS: u64 = 40;
const CATEGORIES: u64 = 14;
const CODES: [&str; 3] = ["en", "fr", "de"];

/// Many commands are refused, because the record is not there, or somebody else was faster.
async fn change<C: Command + DeserializeOwned>(shop: &Shop, json: Value) -> bool {
    match shop.run::<C>(json.clone()).await {
        Ok(_) => true,
        Err(CommandError::Internal(error)) => panic!("{json}: {error:?}"),
        Err(_) => false,
    }
}

async fn version(shop: &Shop, sql: String) -> Option<String> {
    shop.texts(&sql).await.pop()
}

/// One random command. Was it accepted?
async fn change_something(shop: &Shop, random: &mut Random) -> bool {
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

async fn start(db: &PgPool) -> Shop {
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
async fn allow_rebuild(shop: &Shop) {
    shop.sql(
        "UPDATE kernel.index_state SET switched_at = now() - interval '1 hour'
              WHERE slot IS NOT NULL",
    )
    .await;
    let rebuild = shop.database.rebuild_index(&TEST, "search.products");
    rebuild.await.unwrap();
}

async fn random_changes(db: PgPool, seed: u64) {
    let shop = start(&db).await;
    let mut random = Random(seed);
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let mut largest = 0;
    for _ in 0..8 {
        let mut accepted = 0;
        while accepted < 80 {
            accepted += u32::from(change_something(&shop, &mut random).await);
            if random.chance(8) {
                indexer.step().await.unwrap();
            }
            if random.chance(100) {
                allow_rebuild(&shop).await;
            }
        }
        work(&mut indexer).await;
        let followed = shop.content(None).await;
        allow_rebuild(&shop).await;
        work(&mut indexer).await;
        assert_eq!(followed, shop.content(None).await, "seed {seed}");
        largest = largest.max(followed.len());
    }
    assert!(largest > 100, "{largest}");
    compare_with_the_catalog(&shop).await;
}

#[sqlx::test]
async fn after_random_changes(db: PgPool) {
    random_changes(db, 1).await;
}

#[sqlx::test]
async fn after_other_random_changes(db: PgPool) {
    random_changes(db, 0xDEAD_BEEF).await;
}

#[sqlx::test]
async fn after_more_random_changes(db: PgPool) {
    random_changes(db, 1_234_567_890_123).await;
}

/// Asks the other requests of the catalog, which do not share the code of the index.
async fn compare_with_the_catalog(shop: &Shop) {
    let key = shop.app("catalog.view").await;
    let get = async |address: String| shop.get(Some(&key), &address).await;
    let sql = "SELECT code FROM catalog.attribute WHERE public";
    let public: BTreeSet<_> = shop.texts(sql).await.into_iter().collect();
    let languages = shop
        .texts("SELECT code FROM catalog.language ORDER BY code")
        .await;
    let mut count = 0;
    for id in shop.texts("SELECT id::text FROM catalog.product").await {
        let (_, product) = get(format!("/catalog/products/{id}")).await;
        let variants = product["variants"].as_array().unwrap().iter();
        let for_sale = variants.filter(|variant| variant["for_sale"] == true);
        let for_sale: Vec<_> = for_sale.map(|variant| &variant["id"]).collect();
        let (_, offers) = get(format!("/catalog/products/{id}/offers")).await;
        let markets = offers["items"].as_array().unwrap().iter();
        let channels = markets.flat_map(|market| market["channels"].as_array().unwrap());
        let offered = channels.filter(|channel| channel["offered"] == true);
        let mut looks = BTreeMap::new();
        for channel in offered {
            let channel = channel["channel"].as_str().unwrap();
            for language in &languages {
                let address =
                    format!("/catalog/products/{id}/values?channel={channel}&language={language}");
                let (_, values) = get(address).await;
                let attributes = values["attributes"].as_object().unwrap().iter();
                let attributes = attributes
                    .filter(|(code, _)| public.contains(*code))
                    .map(|(code, value)| (code.clone(), value["value"].clone()));
                let attributes = Value::Object(attributes.collect());
                let place = (channel.to_owned(), language.clone());
                looks.insert(place, (values["name"]["value"].clone(), attributes));
            }
        }
        let (status, indexed) = get(format!("/search/products/{id}")).await;
        if for_sale.is_empty() || looks.is_empty() {
            assert_eq!(status, 404, "{id}");
            continue;
        }
        assert_eq!(status, 200, "{id}");
        count += 1;
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let own = indexed["looks"].as_array().unwrap().iter().map(|look| {
            let place = (text(&look["channel"]), text(&look["language"]));
            (place, (look["name"].clone(), look["attributes"].clone()))
        });
        assert_eq!(own.collect::<BTreeMap<_, _>>(), looks, "{id}");
        let own = indexed["variants"].as_array().unwrap().iter();
        assert_eq!(
            own.map(|variant| &variant["id"]).collect::<Vec<_>>(),
            for_sale
        );

        let (_, categories) = get(format!("/catalog/products/{id}/categories")).await;
        let shown = categories["items"].as_array().unwrap().iter();
        let shown = shown.filter(|category| category["shown"] == true);
        let shown: BTreeSet<_> = shown.map(|category| text(&category["id"])).collect();
        let own = indexed["categories"].as_array().unwrap().iter();
        let direct = own.filter(|category| !category["place"].is_null());
        let direct: BTreeSet<_> = direct.map(|category| text(&category["id"])).collect();
        assert_eq!(direct, shown, "{id}");
    }
    assert!(count > 3, "{count}");
}

/// Several people change the shop, and the worker follows them. It is replaced now and then.
#[sqlx::test]
async fn after_changes_at_the_same_time(db: PgPool) {
    let shop = Arc::new(start(&db).await);
    let callers = (1..=4).map(|seed| {
        let shop = Arc::clone(&shop);
        tokio::spawn(async move {
            let mut random = Random(seed * 7_919);
            for _ in 0..300 {
                change_something(&shop, &mut random).await;
                if random.chance(80) {
                    allow_rebuild(&shop).await;
                }
            }
        })
    });
    let callers: Vec<_> = callers.collect();
    let (_stop, stopped) = watch::channel(false);
    while !callers.iter().all(tokio::task::JoinHandle::is_finished) {
        let options = (*db.connect_options()).clone();
        let worker = Worker::new(Database::new(options, &shop.registry), &shop.registry);
        let stopped = stopped.clone();
        let running = tokio::spawn(async move { worker.run(stopped).await });
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        // Like a crash.
        running.abort();
        let _ = running.await;
    }
    for caller in callers {
        caller.await.unwrap();
    }
    let locks = "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory'
        AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
    while shop.number(locks).await > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let followed = shop.content(None).await;
    allow_rebuild(&shop).await;
    work(&mut indexer).await;
    assert_eq!(followed, shop.content(None).await);
    compare_with_the_catalog(&shop).await;
}
