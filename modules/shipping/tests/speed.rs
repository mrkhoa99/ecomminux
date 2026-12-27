//! Measures SC-002. Run it with `cargo test --release -p shipping --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::shop;

/// 100 lines and 100 methods, each with 50 prices and 200 postcodes. It includes the prices of the lines.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_question(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}'
         FROM generate_series(1, 100000) n;
         INSERT INTO pricing.base_price (variant_id, market_id, micros, currency)
         SELECT n, 1, (n % 500 + 1) * 1000000, 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO shipping.weight SELECT n, n % 900 + 1 FROM generate_series(1, 100000) n;
         INSERT INTO shipping.method (market_id, currency, code, name, active, countries, only_postcodes,
             not_postcodes, free_from, limits, prices)
         SELECT 1, 'EUR', 'm' || m, 'Method ' || m, true, '{FR}',
             ARRAY(SELECT (n + 100)::text FROM generate_series(1, 99) n) || '75'::text,
             ARRAY(SELECT (n + 300)::text FROM generate_series(1, 100) n), 100000000,
             ARRAY(SELECT n * 5000 FROM generate_series(1, 50) n),
             ARRAY(SELECT n * 100 + m FROM generate_series(1, 50) n)
         FROM generate_series(1, 50) m;
         INSERT INTO shipping.method (market_id, currency, code, name, active, countries, only_postcodes,
             not_postcodes, limits, prices)
         SELECT 1, 'EUR', 'b' || m, 'Method ' || m, true, '{BE}', '{}', '{}', '{null}', '{100}'
         FROM generate_series(1, 50) m;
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
            "/markets/1/rates?lines={}&country=FR&postcode=75001",
            lines.join(",")
        );
        let begin = Instant::now();
        let (status, answer) = shop.get(&address).await;
        times.push(begin.elapsed());
        let count = |field: &str| answer[field].as_array().unwrap().len();
        assert_eq!((status, count("methods"), count("others")), (200, 50, 50));
    }
    times.sort();
    println!("middle {:?}, 99% {:?}", times[500], times[990]);
    assert!(times[990] < Duration::from_millis(50), "SC-002");
}
