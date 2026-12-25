//! Measures SC-003 and SC-004 with 100,000 products. Run it with
//! `cargo test --release -p catalog --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Instant;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{shop, text};

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_catalog_is_fast(db: PgPool) {
    let shop = shop(&db).await;
    // The old half is archived, as in a shop with many seasons.
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, repeat('text ', 50), CASE WHEN n <= 50000 THEN 'archived'
             WHEN n % 3 = 0 THEN 'draft' ELSE 'active' END FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant
             (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT nextval('catalog.part_id'), p, 'SKU-' || p || '-' || v, 'sku-' || p || '-' || v,
             'shipped', false, ARRAY[v] FROM generate_series(1, 100000) p, generate_series(1, 3) v;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let values: Vec<_> = (0..200).map(|n| n.to_string()).collect();
    let options: Vec<_> = (0..5)
        .map(|n| json!({"name": format!("O{n}"), "values": values}))
        .collect();
    let variant = |n: usize| {
        let (a, b) = ((n % 200).to_string(), (n / 200).to_string());
        json!({"sku": format!("L-{n}"), "values": {"O0": a, "O1": b, "O2": "1", "O3": "2", "O4": "3"}})
    };
    let variants: Vec<_> = (0..1000).map(variant).collect();
    let large = json!({"name": "Large", "options": options, "variants": variants});
    let begin = Instant::now();
    let id = shop.create(large).await.unwrap().id;
    println!("create 1,000 variants: {:?}", begin.elapsed());
    let begin = Instant::now();
    shop.read(id).await;
    println!("read them: {:?}", begin.elapsed());
    let begin = Instant::now();
    shop.edit(id, json!({"name": "Larger"})).await.unwrap();
    println!("change only the name: {:?}", begin.elapsed());

    for start in [
        "state=active",
        "state=archived",
        "state=draft",
        "",
        "sku=sku-77777-2",
    ] {
        let mut slowest = std::time::Duration::ZERO;
        let (mut pages, mut after) = (0, String::new());
        loop {
            let begin = Instant::now();
            let page = shop
                .get(&format!("/products?limit=100&{start}{after}"))
                .await;
            slowest = slowest.max(begin.elapsed());
            pages += 1;
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        println!("{pages} pages of {start:?}, the slowest: {slowest:?}");
    }
}
