//! Measures the time goals of the specs with 100,000 variants. Run it with
//! `cargo test --release -p pricing --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use pricing::api::{base_prices, current_prices};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{FIVE_CENTS, TEN_PERCENT, euro, in_hours, shop, shop_with, yen};

const VARIANTS: i64 = 100_000;

async fn add_variants(db: &PgPool) {
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 20000) n;
         INSERT INTO catalog.variant
             (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT (p - 1) * 5 + v, p, 'SKU-' || (p - 1) * 5 + v, 'sku-' || (p - 1) * 5 + v,
             'shipped', false, ARRAY[v] FROM generate_series(1, 20000) p, generate_series(1, 5) v;
         ANALYZE;",
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn many_prices(db: PgPool) {
    let shop = shop(&db).await;
    add_variants(&db).await;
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

/// Spec 032: 20 running lists with 100,000 prices each, and 5 past prices for each variant.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_lists(db: PgPool) {
    // Spec 034: also with two rules.
    let shop = shop_with(&db, vec![TEN_PERCENT, FIVE_CENTS]).await;
    add_variants(&db).await;
    for list in 0..20 {
        // Spec 060: every second one is for a group.
        let group = if list % 2 == 0 {
            json!("2")
        } else {
            Value::Null
        };
        shop.list_for(group, Some(&in_hours(-1)), None).await;
    }
    sqlx::raw_sql(
        "INSERT INTO pricing.base_price (variant_id, market_id, micros, currency, since)
         SELECT n, 1, 900000000, 'EUR', now() - interval '1 year' FROM generate_series(1, 100000) n;
         INSERT INTO pricing.past_price
         SELECT n, 1, 800000000 + m, 'EUR', now() - interval '10 days' * (m + 1),
             now() - interval '10 days' * m
         FROM generate_series(1, 100000) n, generate_series(1, 5) m;
         INSERT INTO pricing.list_price (list_id, variant_id, quantity, micros, currency, since)
         SELECT l, n, 1, 100000000 + (n::bigint * l * 7919) % 500 * 1000000, 'EUR', now()
         FROM generate_series(1, 20) l, generate_series(1, 100000) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    let clean = sqlx::raw_sql("VACUUM ANALYZE pricing.list_price");
    clean.execute(&db).await.unwrap();
    sqlx::raw_sql("ANALYZE").execute(&db).await.unwrap();
    let mut times = Vec::new();
    for round in 0..1000 {
        let ids = (0..100).map(|n| ((round * 7919 + n * 997) % VARIANTS + 1, 10));
        let ids: Vec<_> = ids.collect();
        let begin = Instant::now();
        let prices = current_prices(&shop.database, 1, Some(2), &ids, None).await;
        times.push(begin.elapsed());
        assert!(
            prices
                .unwrap()
                .iter()
                .flatten()
                .all(|price| price.former.is_some())
        );
    }
    times.sort();
    println!(
        "100 prices with 20 lists: middle {:?}, 99% {:?}",
        times[500], times[990]
    );
    assert!(times[990] < Duration::from_millis(20), "SC-002");
    let begin = Instant::now();
    assert_eq!(shop.plan("1", None, None).await.0, 200);
    let time = begin.elapsed();
    println!("end a list with 100,000 prices: {time:?}");
    assert!(time < Duration::from_secs(10), "SC-003");
}
