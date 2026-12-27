//! Measures SC-002. Run it with `cargo test --release -p tax --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::shop;

/// 100 lines with 20 classes, and a country with 100 rates. It includes the prices of the lines.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_order(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}'
         FROM generate_series(1, 100000) n;
         INSERT INTO pricing.base_price (variant_id, market_id, micros, currency)
         SELECT n, 1, (n % 500 + 1) * 1000000, 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO tax.product SELECT n, 'c' || n % 20 FROM generate_series(1, 100000) n;
         INSERT INTO tax.country (country, classes, percents, starts)
         SELECT country, ARRAY(SELECT 'c' || n % 20 FROM generate_series(1, 99) n) || 'standard'::text,
             ARRAY(SELECT n * 1000 FROM generate_series(1, 99) n) || 200000::bigint,
             ARRAY(SELECT n FROM generate_series(1, 99) n) || NULL::bigint
         FROM unnest('{FR,BE,DE,AT,IT,ES}'::text[]) country;
         INSERT INTO tax.market VALUES (1, 1, true, NULL);
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let mut times = Vec::new();
    for round in 0..1000 {
        let line = |n: i64| format!("{}:3", (round * 7919 + n * 997) % 100_000 + 1);
        let lines: Vec<_> = (0..100).map(line).collect();
        let address = format!(
            "/markets/1/tax?lines={}&country=FR&shipping=4.90",
            lines.join(",")
        );
        let begin = Instant::now();
        let (status, answer) = shop.get(&address).await;
        times.push(begin.elapsed());
        assert_eq!(
            (status, answer["rates"].as_array().map(Vec::len)),
            (200, Some(20))
        );
    }
    times.sort();
    println!("middle {:?}, 99% {:?}", times[500], times[990]);
    assert!(times[990] < Duration::from_millis(50), "SC-002");
}
