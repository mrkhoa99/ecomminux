//! Measures the time goals of the spec with 100,000 variants. Run it with
//! `cargo test --release -p pricing --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use pricing::api::base_prices;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{euro, shop, yen};

const VARIANTS: i64 = 100_000;

#[sqlx::test]
#[ignore = "a measurement"]
async fn many_prices(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 20000) n;
         INSERT INTO catalog.variant
             (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT (p - 1) * 5 + v, p, 'SKU-' || (p - 1) * 5 + v, 'sku-' || (p - 1) * 5 + v,
             'shipped', false, ARRAY[v] FROM generate_series(1, 20000) p, generate_series(1, 5) v;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let line = |n: i64| {
        json!({"sku": format!("SKU-{n}"), "prices": {
            "eu": euro(&format!("{}.90", n % 500)), "jp": yen(&(n % 9000).to_string())}})
    };
    let file: Vec<_> = (1..=VARIANTS).map(line).collect();
    for (what, most) in [("added", 300), ("unchanged", 60)] {
        let begin = Instant::now();
        let (_, end) = shop.load(&file).await;
        assert_eq!(end[what], VARIANTS);
        let time = begin.elapsed();
        println!("load 100,000 lines with 2 prices, {what}: {time:?}");
        assert!(time < Duration::from_secs(most), "SC-001");
    }
    sqlx::raw_sql(
        "DELETE FROM pricing.base_price WHERE variant_id = 100000 AND market_id = 1;
         ANALYZE pricing.base_price;",
    )
    .execute(&db)
    .await
    .unwrap();
    for _ in 0..3 {
        let begin = Instant::now();
        assert_eq!(shop.missing("1").await, ["SKU-100000"]);
        let time = begin.elapsed();
        println!("only the last price is missing: {time:?}");
        assert!(time < Duration::from_secs(2), "SC-002");
    }
    let mut times = Vec::new();
    for round in 0..2000 {
        // Spread over the whole table.
        let ids: Vec<_> = (0..100)
            .map(|n| (round * 7919 + n * 997) % VARIANTS + 1)
            .collect();
        let begin = Instant::now();
        let prices = base_prices(shop.database.read(), 2, &ids).await.unwrap();
        times.push(begin.elapsed());
        assert!(prices.iter().all(Option::is_some));
    }
    times.sort();
    println!(
        "100 prices: middle {:?}, 99% {:?}",
        times[1000], times[1980]
    );
    assert!(times[1980] < Duration::from_millis(10), "SC-003");
}
