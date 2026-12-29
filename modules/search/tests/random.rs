//! SC-002: after random changes of everything, the index is equal to one that is built from the
//! beginning, and to what the catalog says. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::command::Database;
use ecomminux_worker::Worker;
use pricing::api::current_prices;
use serde_json::Value;
use sqlx::postgres::PgPool;
use support::edits::{allow_rebuild, change_something, start};
use support::{Random, Shop, work};
use tokio::sync::watch;

async fn random_changes(db: PgPool, seed: u64) {
    let shop = start(&db).await;
    let mut random = Random(seed);
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let mut largest = 0;
    for _ in 0..8 {
        let mut accepted = 0;
        while accepted < 110 {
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
        let (_, product) = get(format!("/admin/catalog/products/{id}")).await;
        let variants = product["variants"].as_array().unwrap().iter();
        let for_sale = variants.filter(|variant| variant["for_sale"] == true);
        let for_sale: Vec<_> = for_sale.map(|variant| &variant["id"]).collect();
        let (_, offers) = get(format!("/admin/catalog/products/{id}/offers")).await;
        let markets = offers["items"].as_array().unwrap().iter();
        let channels = markets.flat_map(|market| market["channels"].as_array().unwrap());
        let offered = channels.filter(|channel| channel["offered"] == true);
        let mut looks = BTreeMap::new();
        for channel in offered {
            let channel = channel["channel"].as_str().unwrap();
            for language in &languages {
                let address = format!(
                    "/admin/catalog/products/{id}/values?channel={channel}&language={language}"
                );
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
        let (status, indexed) = get(format!("/admin/search/products/{id}")).await;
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

        let (_, categories) = get(format!("/admin/catalog/products/{id}/categories")).await;
        let shown = categories["items"].as_array().unwrap().iter();
        let shown = shown.filter(|category| category["shown"] == true);
        let shown: BTreeSet<_> = shown.map(|category| text(&category["id"])).collect();
        let own = indexed["categories"].as_array().unwrap().iter();
        let direct = own.filter(|category| !category["place"].is_null());
        let direct: BTreeSet<_> = direct.map(|category| text(&category["id"])).collect();
        assert_eq!(direct, shown, "{id}");
    }
    assert!(count > 3, "{count}");
    compare_with_the_prices(shop).await;
}

/// Now and later, each variant has the price that `pricing` says, and the product the lowest of them.
async fn compare_with_the_prices(shop: &Shop) {
    let variants = shop
        .texts("SELECT DISTINCT id::text FROM search.variant")
        .await;
    let asked: Vec<_> = variants.iter().map(|id| (id.parse().unwrap(), 1)).collect();
    let mut priced = 0;
    for market in [1, 2] {
        for hours in [0, 10, 30, 60, 200] {
            // The lists begin and end at full hours after an edit, and this is between them.
            let at = SystemTime::now() + Duration::from_secs(hours * 3600 + 1800);
            let found = current_prices(&shop.database, market, None, &asked, Some(at)).await;
            for ((variant, _), price) in asked.iter().zip(found.unwrap()) {
                let price = price.map_or(-1, |own| own.price.micros());
                let at = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() + hours * 3600 + 1800;
                let sql = format!(
                    "SELECT coalesce((SELECT micros FROM search.variant_price
                         JOIN kernel.index_state USING (slot)
                         WHERE variant_id = {variant} AND market_id = {market}
                             AND starts_at <= to_timestamp({at}) AND ends_at > to_timestamp({at})), -1)"
                );
                let is_there = format!(
                    "SELECT count(*) FROM search.variant v JOIN kernel.index_state USING (slot)
                     JOIN search.price USING (slot, product_id)
                     WHERE v.id = {variant} AND market_id = {market}"
                );
                if shop.number(&is_there).await > 0 {
                    assert_eq!(shop.number(&sql).await, price, "{variant}, {hours} hours");
                    priced += u32::from(price >= 0);
                }
            }
            let at = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() + hours * 3600 + 1800;
            let wrong = format!(
                "SELECT count(*) FROM search.price p JOIN kernel.index_state USING (slot),
                     LATERAL (SELECT min(micros) AS low, max(micros) AS high
                         FROM search.variant_price v
                         WHERE v.slot = p.slot AND v.product_id = p.product_id
                             AND v.market_id = p.market_id AND v.starts_at <= to_timestamp({at})
                             AND v.ends_at > to_timestamp({at})) v
                 WHERE p.starts_at <= to_timestamp({at}) AND p.ends_at > to_timestamp({at})
                     AND (p.micros, p.highest) IS DISTINCT FROM (low, high)"
            );
            assert_eq!(shop.number(&wrong).await, 0, "{hours} hours");
        }
    }
    assert!(priced > 10, "{priced}");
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
