//! Measures SC-003. Run it with `cargo test --release -p invoicing --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::time::Instant;

use ecomminux_kernel::Module;
use invoicing::Invoicing;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, body, follow, pay, place, shop_with};

const ORDERS: u32 = 300;

/// Orders with 20 lines, in a shop with a million old documents.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_invoices(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Invoicing)];
    let shop = shop_with(&db, more, true).await;
    let mut goods = Vec::new();
    for number in 0..20 {
        goods.push(shop.sold(&format!("SKU-{number}"), "10", json!({})).await);
    }
    let seller = json!({"market": "1", "name": "Shirts Ltd", "street": "2 Port", "city": "Lyon", "country": "FR",
        "tax_number": "FR1", "invoice_prefix": "INV-", "credit_prefix": "CN-"});
    shop.run::<invoicing::api::SetSeller>(seller).await.unwrap();
    follow(&shop).await;
    sqlx::raw_sql(
        "UPDATE inventory.level SET quantity = 1000000;
         INSERT INTO invoicing.document (kind, prefix, place, order_id, market_id, content)
         SELECT 'invoice', 'INV-', n, 1000000 + n, 1, '{}' FROM generate_series(1, 1000000) n;
         UPDATE invoicing.series SET last = 1000000 WHERE prefix = 'INV-'",
    )
    .execute(&db)
    .await
    .unwrap();
    // PostgreSQL does this by itself after a while.
    sqlx::raw_sql("VACUUM ANALYZE").execute(&db).await.unwrap();
    for _ in 0..ORDERS {
        for variant in &goods {
            shop.put_in(ANNA, variant, 1).await;
        }
        shop.to_paris(ANNA).await;
        let totals = shop.read(ANNA).await;
        let total = totals["total"]["amount"].as_str().unwrap();
        let (status, answer) = place(&shop, ANNA, body(total)).await;
        assert_eq!(status, 200, "{answer}");
        pay(&shop, ANNA, answer["number"].as_str().unwrap()).await;
    }
    let begin = Instant::now();
    follow(&shop).await;
    let rate = f64::from(ORDERS) / begin.elapsed().as_secs_f64();
    let new = "SELECT count(*) FROM invoicing.document WHERE place > 1000000";
    assert_eq!(shop.number(new).await, i64::from(ORDERS));
    println!("{rate:.0} invoices in a second, with the other followers");
    assert!(rate > 100.0, "SC-003");
}
