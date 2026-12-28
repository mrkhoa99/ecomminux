//! Measures SC-002 of M1 and M2. Run it with `cargo test --release -p promotion --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use promotion::api::discounts;
use sqlx::postgres::PgPool;
use support::shop;

/// 100 lines, 10 codes and 100 running promotions: half with 1,000 products each, a quarter with 10 categories, and a quarter for all.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_cart(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}'
         FROM generate_series(1, 100000) n;
         INSERT INTO catalog.category (id, parent_id, place, name, description, visible)
         OVERRIDING SYSTEM VALUE
         SELECT n, CASE WHEN n > 100 THEN n - 100 END, n, 'Category ' || n, '', true
         FROM generate_series(1, 1000) n;
         INSERT INTO catalog.category_product (category_id, product_id, place)
         SELECT DISTINCT 901 + (n * m * 7) % 100, n, n * 5 + m
         FROM generate_series(1, 100000) n, generate_series(1, 1) m;
         INSERT INTO pricing.base_price (variant_id, market_id, micros, currency)
         SELECT n, 1, (n % 500 + 1) * 1000000, 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO promotion.promotion (market_id, currency, name, starts_at, percent, amount, buy, free,
             products, categories, combines)
         SELECT 1, 'EUR', 'Promotion ' || p, now() - interval '1 day',
             CASE WHEN p % 3 = 0 THEN 10000 END, CASE WHEN p % 3 = 1 THEN 100 END,
             CASE WHEN p % 3 = 2 THEN 50 END, CASE WHEN p % 3 = 2 THEN 1 END,
             CASE WHEN p % 4 < 2 THEN ARRAY(SELECT (p * 1009 + n * 97) % 100000 + 1
                 FROM generate_series(1, 1000) n) ELSE '{}' END,
             CASE WHEN p % 4 = 2 THEN ARRAY(SELECT (p * 7 + n * 13) % 1000 + 1
                 FROM generate_series(1, 10) n) ELSE '{}' END,
             p % 5 < 3
         FROM generate_series(1, 100) p;
         INSERT INTO promotion.promotion (market_id, currency, name, starts_at, percent,
             products, categories, combines, needs_code)
         SELECT 1, 'EUR', 'With code ' || p, now() - interval '1 day', 10000, '{}', '{}', true, true
         FROM generate_series(1, 10000) p;
         INSERT INTO promotion.coupon (promotion_id, market_id, code, uses)
         SELECT 101 + n % 10000, 1, 'CODE-' || n, 5 FROM generate_series(1, 100000) n;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let mut times = Vec::new();
    for round in 0..1000 {
        let lines: Vec<_> = (0..100)
            .map(|n| ((round * 7919 + n * 997) % 100_000 + 1, 3))
            .collect();
        let code = |n: i64| format!("code-{}", (round * 7919 + n * 997) % 100_000 + 1);
        let codes: Vec<_> = (0..10).map(code).collect();
        let codes: Vec<_> = codes.iter().map(String::as_str).collect();
        let begin = Instant::now();
        let answer = discounts(&shop.database, 1, None, &lines, &codes, None)
            .await
            .unwrap();
        times.push(begin.elapsed());
        assert_eq!(answer.discounts.len() + answer.others.len(), 110);
        assert!(answer.discounts.len() > 20, "{}", answer.discounts.len());
    }
    times.sort();
    println!(
        "100 lines, 100 promotions, 10 codes: middle {:?}, 99% {:?}",
        times[500], times[990]
    );
    assert!(times[990] < Duration::from_millis(50), "SC-002");
}
