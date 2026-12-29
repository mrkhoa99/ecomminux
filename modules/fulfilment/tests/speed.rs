//! Measures SC-003. Run it with `cargo test --release -p fulfilment --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::time::{Duration, Instant};

use ecomminux_kernel::Module;
use fulfilment::Fulfilment;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, body, key, pay, place, shop_with};

/// 20 lines, in a shop with a million old parcels.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_parcel(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Fulfilment)];
    let shop = shop_with(&db, more, true).await;
    let mut goods = Vec::new();
    for number in 0..20 {
        goods.push(shop.sold(&format!("SKU-{number}"), "10", json!({})).await);
    }
    sqlx::raw_sql(
        "UPDATE inventory.level SET quantity = 1000000;
         INSERT INTO fulfilment.parcel (order_id, location_id) SELECT 1000000 + n, 1 FROM generate_series(1, 1000000) n;
         INSERT INTO fulfilment.parcel_line SELECT n, 1, 1 FROM generate_series(1, 1000000) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    sqlx::raw_sql("VACUUM ANALYZE").execute(&db).await.unwrap();
    let staff = key(&shop, &["fulfilment.send"]).await;
    let mut times = Vec::new();
    for _ in 0..200 {
        for variant in &goods {
            shop.put_in(ANNA, variant, 1).await;
        }
        shop.to_paris(ANNA).await;
        let totals = shop.read(ANNA).await;
        let total = totals["total"]["amount"].as_str().unwrap();
        let (status, answer) = place(&shop, ANNA, body(total)).await;
        assert_eq!(status, 200, "{answer}");
        pay(&shop, ANNA, answer["number"].as_str().unwrap()).await;
        let address = format!(
            "admin/fulfilment/orders/{}/parcels",
            answer["id"].as_str().unwrap()
        );
        let who = Some(("Authorization", &*staff));
        let all = json!({"location": "1"});
        let begin = Instant::now();
        let (status, answer) = shop.request(who, "POST", &address, None, &all).await;
        times.push(begin.elapsed());
        assert_eq!(status, 200, "{answer}");
    }
    times.sort();
    println!("parcel: middle {:?}, 99% {:?}", times[100], times[197]);
    assert!(times[197] < Duration::from_millis(50), "SC-003");
}
