//! Measures SC-002. Run it with `cargo test --release -p cart --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::shop;

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_shop(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}'
         FROM generate_series(1, 100000) n;
         INSERT INTO pricing.base_price (market_id, variant_id, micros, currency)
         SELECT 1, n, 1000000 * (n % 90 + 1), 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO inventory.level SELECT n, 1, n % 50, 1, 0 FROM generate_series(1, 100000) n;
         INSERT INTO cart.cart (owner, channel_id) SELECT 'visitor ' || n, 1 FROM generate_series(1, 1000000) n;
         INSERT INTO cart.line (cart_id, variant_id, quantity)
         SELECT c, (c * 7 + l) % 100000 + 1, l FROM generate_series(1, 1000000) c, generate_series(1, 2) l;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    for table in [
        "catalog.product",
        "catalog.variant",
        "pricing.base_price",
        "inventory.level",
        "cart.cart",
        "cart.line",
    ] {
        let clean = sqlx::AssertSqlSafe(format!("VACUUM ANALYZE {table}"));
        sqlx::raw_sql(clean).execute(&db).await.unwrap();
    }
    let (mut adds, mut reads) = (Vec::new(), Vec::new());
    for guest in 0..20_i64 {
        let text = format!("{guest:064}");
        for n in 0..100 {
            let id = ((guest * 7919 + n * 997) % 100_000 + 1).to_string();
            let begin = Instant::now();
            let (status, _) = shop.put_in(&text, &id, 2).await;
            adds.push(begin.elapsed());
            assert_eq!(status, 200);
        }
        for _ in 0..50 {
            let begin = Instant::now();
            let (_, cart) = shop.send(&text, "GET", "eu_web", Value::Null).await;
            reads.push(begin.elapsed());
            assert_eq!(cart["lines"].as_array().unwrap().len(), 100);
        }
    }
    for (what, times, most) in [
        ("adding a line", &mut adds, 20),
        ("reading 100 lines", &mut reads, 50),
    ] {
        times.sort();
        let (middle, slow) = (times[times.len() / 2], times[times.len() * 99 / 100]);
        println!("{what}: middle {middle:?}, 99% {slow:?}");
        assert!(slow < Duration::from_millis(most), "SC-002");
    }
}
