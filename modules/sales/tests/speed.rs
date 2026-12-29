//! Measures SC-003 of placing, finishing and cancelling an order. Run it with `cargo test --release -p sales --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use payment::api::{SetMethods, settle};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, body, key, pay, place, saved, shop, with};

/// 20 lines with two discounts, in a shop with 100,000 products and a million old orders.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_order(db: PgPool) {
    let shop = shop(&db).await;
    let methods = ["test", "cash_on_delivery"].map(|one| json!({"provider": one, "name": one}));
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    shop.promotion("Spring", "10", &[], None).await;
    shop.promotion("Early", "5", &["EARLY"], None).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT n, n, 'SKU-' || n, 'sku-' || n, 'shipped', false, '{}' FROM generate_series(1, 100000) n;
         INSERT INTO pricing.base_price (market_id, variant_id, micros, currency)
         SELECT 1, n, 1000000 * (n % 90 + 1), 'EUR' FROM generate_series(1, 100000) n;
         INSERT INTO inventory.level SELECT n, 1, 100000, 1, 0 FROM generate_series(1, 100000) n;
         INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
             prices_include_tax, email, name, street, city, country, discounts, taxes)
         SELECT 'old ' || n, 'visitor ' || n, 1, 1, 'EUR', n, 0, 0, n, true, 'a@example.com', 'A', 'B', 'C', 'FR', '[]', '[]'
         FROM generate_series(1, 1000000) n;
         INSERT INTO sales.line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total, discount, tax)
         SELECT n, 0, 1, 1, 'SKU-1', 'Product 1', '{}', 1, n, 0, 0 FROM generate_series(1, 1000000) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    sqlx::raw_sql("VACUUM ANALYZE").execute(&db).await.unwrap();
    let (mut times, mut cash, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    let mut confirmed = Vec::new();
    for round in 0..300 {
        for line in 0..20 {
            let variant = (round * 131 + line * 977) % 100_000 + 1;
            shop.put_in(ANNA, &variant.to_string(), 1 + line % 3).await;
        }
        shop.to_paris(ANNA).await;
        shop.choose(ANNA, "codes", json!({"codes": ["EARLY"]}))
            .await;
        let totals = shop.read(ANNA).await;
        let payment = match round % 3 {
            0 => json!({"provider": "test", "token": "approve"}),
            1 => json!({"provider": "test", "token": "decline"}),
            _ => json!({"provider": "cash_on_delivery"}),
        };
        let payment = json!({"payment": payment});
        let body = with(body(totals["total"]["amount"].as_str().unwrap()), payment);
        let begin = Instant::now();
        let (status, answer) = place(&shop, ANNA, body).await;
        times.push(begin.elapsed());
        if round % 3 == 2 {
            cash.push(begin.elapsed());
        }
        assert_eq!(status, 200, "{answer}");
        // The provider is not a part of the time.
        settle(&shop.database, round + 1).await.unwrap();
        let begin = Instant::now();
        let (status, answer) = pay(&shop, ANNA, answer["number"].as_str().unwrap()).await;
        ends.push(begin.elapsed());
        assert_eq!(status, 200, "{answer}");
        assert_ne!(answer["state"], "pending");
        if answer["state"] == "confirmed" {
            confirmed.push(answer["id"].as_str().unwrap().to_owned());
        }
    }
    // The declined third holds nothing.
    assert_eq!(saved(&shop).await[2], 4000);
    let staff = key(&shop, &["sales.cancel"]).await;
    let mut cancels = Vec::new();
    for id in confirmed {
        let address = format!("admin/sales/orders/{id}/cancel");
        let who = Some(("Authorization", &*staff));
        let reason = json!({"reason": "other"});
        let begin = Instant::now();
        let (status, answer) = shop.request(who, "POST", &address, None, &reason).await;
        cancels.push(begin.elapsed());
        assert_eq!(status, 200, "{answer}");
    }
    assert_eq!(saved(&shop).await[2], 0);
    cancels.sort();
    println!("cancel: middle {:?}, 99% {:?}", cancels[100], cancels[197]);
    assert!(
        cancels[197] < Duration::from_millis(50),
        "SC-003 of cancelling"
    );
    cash.sort();
    println!(
        "cash on delivery: middle {:?}, 99% {:?}",
        cash[50], cash[98]
    );
    ends.sort();
    println!("finish: middle {:?}, 99% {:?}", ends[150], ends[297]);
    assert!(ends[297] < Duration::from_millis(50), "SC-003 of finishing");
    times.sort();
    println!("order: middle {:?}, 99% {:?}", times[150], times[297]);
    assert!(times[297] < Duration::from_millis(150), "SC-003");
}
