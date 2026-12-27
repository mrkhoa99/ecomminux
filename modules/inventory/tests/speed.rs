//! Measures SC-002 and SC-003 of the stock levels, and SC-002 of the reservations. Run it with `cargo test --release -p inventory --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use inventory::api::stock_levels;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, selling_shop, shop};

async fn shop_with_variants(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    add_variants(db).await;
    shop
}

async fn add_variants(db: &PgPool) {
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}'
         FROM generate_series(1, 100000) n;
         ANALYZE;",
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_file(db: PgPool) {
    let shop = shop_with_variants(&db).await;
    let line =
        |n: i32| json!({"sku": format!("SKU-{n}"), "levels": {"paris": n % 90, "lyon": n % 7}});
    let file: Vec<_> = (1..=100_000).map(line).collect();
    for (what, most) in [("added", 300), ("unchanged", 60)] {
        let begin = Instant::now();
        let (_, end) = shop.load(&file).await;
        assert_eq!(end[what], 100_000, "{end}");
        let time = begin.elapsed();
        println!("100,000 lines with 2 locations, {what}: {time:?}");
        assert!(time < Duration::from_secs(most), "SC-002");
    }
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn many_levels(db: PgPool) {
    let shop = shop_with_variants(&db).await;
    sqlx::raw_sql(
        "INSERT INTO inventory.location (code, name) SELECT 'l' || n, 'L' FROM generate_series(3, 10) n;
         INSERT INTO inventory.level SELECT v, l, (v * l) % 50, 1, 0
         FROM generate_series(1, 100000) v, generate_series(1, 10) l;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    let clean = sqlx::raw_sql("VACUUM ANALYZE inventory.level");
    clean.execute(&db).await.unwrap();
    let mut times = Vec::new();
    for round in 0..2000_i64 {
        let ids: Vec<_> = (0..100)
            .map(|n| (round * 7919 + n * 997) % 100_000 + 1)
            .collect();
        let begin = Instant::now();
        let levels = stock_levels(shop.database.read(), &ids).await.unwrap();
        times.push(begin.elapsed());
        assert_eq!(levels.len(), 1000);
    }
    times.sort();
    println!(
        "100 variants at 10 locations: middle {:?}, 99% {:?}",
        times[1000], times[1980]
    );
    assert!(times[1980] < Duration::from_millis(10), "SC-003");
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn large_orders(db: PgPool) {
    let shop = selling_shop(&db).await;
    add_variants(&db).await;
    sqlx::raw_sql(
        "INSERT INTO inventory.location (code, name) SELECT 'l' || n, 'L' FROM generate_series(4, 10) n;
         UPDATE inventory.market SET locations = ARRAY(SELECT generate_series(1, 10)) WHERE market_id = 1;
         INSERT INTO inventory.level SELECT v, l, (v * l) % 50 + 20, 1, 0
         FROM generate_series(1, 100000) v, generate_series(1, 10) l;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    let clean = sqlx::raw_sql("VACUUM ANALYZE inventory.level");
    clean.execute(&db).await.unwrap();
    let mut times = Vec::new();
    for order in 0..1000_i64 {
        let ids = (0..100).map(|n| ((order * 7919 + n * 997) % 100_000 + 1).to_string());
        let ids: Vec<_> = ids.collect();
        let lines: Vec<_> = ids.iter().map(|id| (id.as_str(), 2)).collect();
        let begin = Instant::now();
        shop.reserve(order, 1, &lines).await.unwrap();
        times.push(begin.elapsed());
    }
    times.sort();
    println!(
        "an order with 100 variants: middle {:?}, 99% {:?}",
        times[500], times[990]
    );
    assert!(
        times[990] < Duration::from_millis(50),
        "SC-002 of the reservations"
    );

    // Everybody wants the same variant.
    let shop = std::sync::Arc::new(shop);
    sqlx::raw_sql("UPDATE inventory.level SET quantity = 100000 WHERE variant_id = 1")
        .execute(&db)
        .await
        .unwrap();
    let begin = Instant::now();
    let callers: Vec<_> = (0..20)
        .map(|caller| {
            let shop = std::sync::Arc::clone(&shop);
            tokio::spawn(async move {
                for order in 0..100 {
                    let order = 10_000 + caller * 100 + order;
                    shop.reserve(order, 1, &[("1", 1)]).await.unwrap();
                }
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    println!(
        "2,000 orders of the same variant from 20 callers: {:?}",
        begin.elapsed()
    );
}
