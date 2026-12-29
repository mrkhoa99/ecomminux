//! Measures SC-002. Run it with `cargo test --release -p checkout --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, shop};

/// 100 lines with two tax rates, two discounts, one of them with a code, and two methods, in a shop with 100,000 other buyers.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_cart(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.promotion("Spring", "10", &[], None).await;
    shop.promotion("Early", "5", &["EARLY"], None).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}' FROM generate_series(1, 100000) n;
         INSERT INTO pricing.base_price (market_id, variant_id, micros, currency)
         SELECT 1, n, 1000000 * (n % 90 + 1), 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO inventory.level SELECT n, 1, 50, 1, 0 FROM generate_series(1, 100000) n;
         INSERT INTO tax.product SELECT n, 'books' FROM generate_series(1, 100000, 2) n;
         INSERT INTO cart.cart (owner, channel_id) SELECT 'visitor ' || n, 1 FROM generate_series(1, 100000) n;
         INSERT INTO cart.line (cart_id, variant_id, quantity)
         SELECT c, (c * 7 + l) % 100000 + 1, l FROM generate_series(1, 100000) c, generate_series(1, 2) l;
         INSERT INTO checkout.choice (owner, channel_id, country) SELECT 'visitor ' || n, 1, 'FR' FROM generate_series(1, 100000) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    sqlx::raw_sql("VACUUM ANALYZE").execute(&db).await.unwrap();
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "codes", json!({"codes": ["EARLY"]}))
        .await;
    let mut times = Vec::new();
    for round in 0..10 {
        shop.send(ANNA, "DELETE", "cart/channels/eu_web/lines", Value::Null)
            .await;
        for n in 0..100 {
            shop.put_in(
                ANNA,
                &((round * 7919 + n * 997) % 100_000 + 1).to_string(),
                2,
            )
            .await;
        }
        for _ in 0..100 {
            let begin = Instant::now();
            let answer = shop.read(ANNA).await;
            times.push(begin.elapsed());
            assert_eq!(answer["missing"], json!([]));
            assert_eq!(answer["discounts"].as_array().unwrap().len(), 2);
            assert_eq!(answer["taxes"].as_array().unwrap().len(), 2);
        }
    }
    times.sort();
    println!("middle {:?}, 99% {:?}", times[500], times[990]);
    assert!(times[990] < Duration::from_millis(100), "SC-002");
}
