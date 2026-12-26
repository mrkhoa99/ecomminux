//! Measures the time goals of the spec. Run it with
//! `cargo test --release -p search --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use catalog::api::{AddChannel, EditCategory, EditProduct};
use ecomminux_kernel::command::Database;
use ecomminux_worker::Worker;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, TEST, shop, work};
use tokio::sync::watch;

/// COUNT products with 3 variants, 4 channels and 2 languages. Half of the products are in the category 1.
const PRODUCTS: &str = "
    INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
    VALUES ('eu', 'EU', 'EUR', '{FR}', true, true), ('us', 'US', 'USD', '{US}', true, true);
    INSERT INTO catalog.channel (market_id, code, name, open)
    SELECT 1 + n % 2, 'c' || n, 'Channel', true FROM generate_series(1, 4) n;
    INSERT INTO catalog.language (code, name, main) VALUES ('en', 'English', true);
    INSERT INTO catalog.language (code, name, main) VALUES ('fr', 'French', false);
    INSERT INTO catalog.attribute (code, name, owner, kind, choices, required, public)
    SELECT 'a' || n, 'A', 'product', 'text', '[]', false, n <= 5 FROM generate_series(1, 10) n;
    INSERT INTO catalog.product (name, description, state, attributes)
    SELECT 'Product ' || n, repeat('A long text. ', 50), 'active', (
        SELECT jsonb_object_agg('a' || a, 'value ' || n % 100) FROM generate_series(1, 10) a)
    FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.product_option (id, product_id, place, name)
    SELECT 10000000 + n, n, 0, 'Size' FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.option_value (id, option_id, place, value)
    SELECT 20000000 + n * 3 + v, 10000000 + n, v, (ARRAY['S', 'M', 'L'])[v + 1]
    FROM generate_series(1, COUNT) n, generate_series(0, 2) v;
    INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
    SELECT 30000000 + n * 3 + v, n, 'S' || n || '-' || v, 's' || n || '-' || v, 'shipped', false,
        ARRAY[20000000 + n * 3 + v]
    FROM generate_series(1, COUNT) n, generate_series(0, 2) v;
    INSERT INTO catalog.special_value (product_id, language_id, name)
    SELECT n, 2, 'Produit ' || n FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.category (place, name, description, visible)
    SELECT n, 'Category ' || n, '', true FROM generate_series(1, 500) n;
    INSERT INTO catalog.category_product SELECT 1, n, n FROM generate_series(1, COUNT / 2) n;
    INSERT INTO catalog.category_product SELECT 2 + n % 400, n, n FROM generate_series(1, COUNT) n;
    ANALYZE;";

#[sqlx::test]
#[ignore = "a measurement"]
async fn edits_are_soon_in_the_index(db: PgPool) {
    let shop = shop(&db).await;
    shop.sql(&PRODUCTS.replace("COUNT", "20000")).await;
    let mut indexer = shop.indexer().await;
    println!("20,000 products: {:?}", work(&mut indexer).await);
    let size = "SELECT sum(pg_total_relation_size(c.oid))::bigint / 1000000 FROM pg_class c
        WHERE relnamespace = 'search'::regnamespace AND relkind = 'r'";
    println!("size: {} MB", shop.number(size).await);
    shop.sql("ANALYZE").await;

    let mut times = Vec::new();
    for id in 1..=100 {
        let edit = json!({"id": id.to_string(), "version": "1", "name": "Another name"});
        shop.run::<EditProduct>(edit).await.unwrap();
        times.push(work(&mut indexer).await);
    }
    times.sort();
    println!(
        "one product: middle {:?}, slowest {:?}",
        times[50], times[99]
    );
    assert!(times[99] < Duration::from_secs(1), "SC-001");

    let edit = json!({"id": "1", "version": "1", "visible": false});
    shop.run::<EditCategory>(edit).await.unwrap();
    let time = work(&mut indexer).await;
    println!("hide a category with 10,000 products: {time:?}");
    assert!(time < Duration::from_secs(30), "SC-003");

    let begin = Instant::now();
    let key = shop.app("catalog.view").await;
    for id in 1..=100 {
        let (status, _) = shop
            .get(Some(&key), &format!("/search/products/{id}"))
            .await;
        assert_eq!(status, 200);
    }
    println!("read one: {:?}", begin.elapsed() / 100);
}

/// Edits products until `done`, and measures how long the index needs for each.
async fn edit_until(shop: &Shop, done: impl AsyncFn() -> bool) -> Vec<Duration> {
    let mut times = Vec::new();
    while !done().await {
        let id = times.len() * 97 + 1;
        let sql = format!("SELECT version FROM catalog.product WHERE id = {id}");
        let version = shop.number(&sql).await.to_string();
        let name = format!("Edit {version}");
        let edit = json!({"id": id.to_string(), "version": version, "name": name});
        shop.run::<EditProduct>(edit).await.unwrap();
        let begin = Instant::now();
        let found = format!(
            "SELECT count(*) FROM search.product p JOIN kernel.index_state s USING (slot)
             WHERE p.product_id = {id} AND p.channel_id = 1 AND p.language = 'en'
                 AND p.name = '{name}'"
        );
        while shop.number(&found).await == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        times.push(begin.elapsed());
    }
    times.sort();
    times
}

fn print(what: &str, times: &[Duration]) {
    let (count, middle) = (times.len(), times[times.len() / 2]);
    println!(
        "{what}: {count} times, middle {middle:?}, slowest {:?}",
        times[count - 1]
    );
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_catalog_is_built_again(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let count = std::env::var("ECOMMINUX_TEST_PRODUCTS").unwrap_or("200000".to_owned());
    let begin = Instant::now();
    shop.sql(&PRODUCTS.replace("COUNT", &count)).await;
    println!("{count} products made in {:?}", begin.elapsed());
    let begin = Instant::now();
    let (stop, stopped) = watch::channel(false);
    let options = (*db.connect_options()).clone();
    let worker = Worker::new(Database::new(options, &shop.registry), &shop.registry);
    let worker = tokio::spawn(async move { worker.run(stopped).await });
    while shop
        .number("SELECT count(*) FROM kernel.index_state WHERE slot IS NOT NULL")
        .await
        == 0
    {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("first build: {:?}", begin.elapsed());

    // Shoppers read the first page of a category all the time.
    let reader = {
        let (shop, stopped) = (Arc::clone(&shop), stop.subscribe());
        tokio::spawn(async move {
            let mut times = Vec::new();
            while !*stopped.borrow() {
                let begin = Instant::now();
                let rows = "SELECT count(*) FROM (
                    SELECT p.name FROM kernel.index_state s
                    JOIN search.product_category c ON c.slot = s.slot AND c.category_id = 1
                    JOIN search.product p ON p.slot = s.slot AND p.product_id = c.product_id
                        AND p.channel_id = 1 AND p.language = 'en'
                    ORDER BY c.place LIMIT 24) t";
                assert_eq!(shop.number(rows).await, 24);
                times.push(begin.elapsed());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            times.sort();
            times
        })
    };
    let begin = Instant::now();
    let quiet = edit_until(&shop, async || begin.elapsed() > Duration::from_secs(5)).await;
    print("edits, nothing else to do", &quiet);

    shop.sql("UPDATE kernel.index_state SET switched_at = now() - interval '1 hour'")
        .await;
    let old = shop.slot().await;
    let begin = Instant::now();
    shop.database
        .rebuild_index(&TEST, "search.products")
        .await
        .unwrap();
    let times = edit_until(&shop, async || shop.slot().await != old).await;
    let rebuild = begin.elapsed();
    println!("rebuild: {rebuild:?}");
    print("edits during the rebuild", &times);
    let mut slowest = times[times.len() - 1];

    let begin = Instant::now();
    let channel = json!({"market": "1", "code": "new", "name": "New"});
    let channel = shop.run::<AddChannel>(channel).await.unwrap().id;
    let last = format!(
        "SELECT count(*) FROM search.product p JOIN kernel.index_state s USING (slot)
         WHERE product_id = {count} AND channel_id = {channel}"
    );
    let times = edit_until(&shop, async || shop.number(&last).await > 0).await;
    println!("a new channel: {:?}", begin.elapsed());
    print("edits during it", &times);
    slowest = slowest.max(times[times.len() - 1]);

    stop.send(true).unwrap();
    let pages = reader.await.unwrap();
    print("a page of a category", &pages);
    worker.await.unwrap();
    // The goals are for this many.
    if count == "200000" {
        assert!(rebuild < Duration::from_secs(120), "SC-001");
        assert!(slowest < Duration::from_secs(2), "SC-002");
        assert!(pages[pages.len() - 1] < Duration::from_millis(50), "SC-003");
    }
}
