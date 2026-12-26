//! Measures the time goals of the spec. Run it with
//! `cargo test --release -p search --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use catalog::api::{EditCategory, EditProduct};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{shop, work};

/// 20,000 products with 3 variants, 4 channels and 2 languages. Half of the products are in the
/// category 1, and some have special values.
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
    FROM generate_series(1, 20000) n;
    INSERT INTO catalog.product_option (id, product_id, place, name)
    SELECT 1000000 + n, n, 0, 'Size' FROM generate_series(1, 20000) n;
    INSERT INTO catalog.option_value (id, option_id, place, value)
    SELECT 2000000 + n * 3 + v, 1000000 + n, v, (ARRAY['S', 'M', 'L'])[v + 1]
    FROM generate_series(1, 20000) n, generate_series(0, 2) v;
    INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
    SELECT 3000000 + n * 3 + v, n, 'S' || n || '-' || v, 's' || n || '-' || v, 'shipped', false,
        ARRAY[2000000 + n * 3 + v]
    FROM generate_series(1, 20000) n, generate_series(0, 2) v;
    INSERT INTO catalog.special_value (product_id, language_id, name)
    SELECT n, 2, 'Produit ' || n FROM generate_series(1, 20000) n;
    INSERT INTO catalog.category (place, name, description, visible)
    SELECT n, 'Category ' || n, '', true FROM generate_series(1, 500) n;
    INSERT INTO catalog.category_product SELECT 1, n, n FROM generate_series(1, 10000) n;
    INSERT INTO catalog.category_product SELECT 2 + n % 400, n, n FROM generate_series(1, 20000) n;
    ANALYZE;";

#[sqlx::test]
#[ignore = "a measurement"]
async fn edits_are_soon_in_the_index(db: PgPool) {
    let shop = shop(&db).await;
    shop.sql(PRODUCTS).await;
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
