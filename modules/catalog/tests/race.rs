//! Many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use catalog::api::EditProduct;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, shop};

#[sqlx::test]
async fn one_of_ten_products_gets_a_sku(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut saved = 0;
                for n in 0..100 {
                    // Each has two SKUs. Every second worker gives them in the other order.
                    let mut skus = [format!("a{n}"), format!("B{n}")];
                    if worker % 2 == 0 {
                        skus.reverse();
                    }
                    let variant =
                        |n: usize| json!({"sku": skus[n], "values": {"No": n.to_string()}});
                    let product = json!({
                        "name": format!("{worker}"),
                        "options": [{"name": "No", "values": ["0", "1"]}],
                        "variants": [variant(0), variant(1)],
                    });
                    match shop.create(product).await {
                        Ok(_) => saved += 1,
                        error => {
                            let found = support::problems(error);
                            let expected = [0, 1].map(|n| (format!("variants[{n}].sku"), "taken"));
                            assert_eq!(found, expected);
                        }
                    }
                }
                saved
            })
        })
        .collect();
    let mut saved = 0;
    for worker in workers {
        saved += worker.await.unwrap();
    }
    assert_eq!(saved, 100);
    let parts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM catalog.product), (SELECT count(*) FROM catalog.variant),
             (SELECT count(*) FROM catalog.product_option), (SELECT count(*) FROM catalog.option_value)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(parts, (100, 200, 100, 200));
}

/// Each edit adds a word to the description, and makes the barcode the new version.
async fn edit(shop: &Shop, id: i64, word: &str) -> bool {
    let product = shop.read(id).await;
    check_whole(&product);
    let version = support::number(&product["version"]);
    let words = format!("{} {word}", support::text(&product["description"]));
    let variant = json!({
        "id": product["variants"][0]["id"],
        "barcode": (version + 1).to_string(),
    });
    let edit = json!({
        "id": id.to_string(), "version": product["version"], "description": words,
        "variants": [variant],
    });
    match shop.run::<EditProduct>(edit).await {
        Ok(_) => true,
        Err(error) => {
            assert_eq!(error.kind(), "conflict");
            false
        }
    }
}

/// All parts must belong to the same version.
fn check_whole(product: &Value) {
    let version = support::number(&product["version"]);
    let words = support::text(&product["description"]);
    let words = i64::try_from(words.split_whitespace().count()).unwrap();
    assert_eq!(words + 1, version);
    if version > 1 {
        assert_eq!(product["variants"][0]["barcode"], version.to_string());
    }
}

#[sqlx::test]
async fn no_accepted_edit_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut ids = Vec::new();
    for n in 0..3 {
        let product = support::book(&n.to_string());
        ids.push(shop.create(product).await.unwrap().id);
    }
    let done = Arc::new(AtomicBool::new(false));
    let reader = {
        let (shop, done, ids) = (Arc::clone(&shop), Arc::clone(&done), ids.clone());
        tokio::spawn(async move {
            let mut reads = 0;
            while !done.load(Ordering::Relaxed) {
                for id in &ids {
                    check_whole(&shop.read(*id).await);
                    reads += 1;
                }
            }
            reads
        })
    };
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                let mut accepted = Vec::new();
                for n in 0..100 {
                    let id = ids[n % 3];
                    let word = format!("w{worker}-{n}");
                    if edit(&shop, id, &word).await {
                        accepted.push((id, word));
                    }
                }
                accepted
            })
        })
        .collect();
    let mut accepted = HashSet::new();
    for worker in workers {
        accepted.extend(worker.await.unwrap());
    }
    done.store(true, Ordering::Relaxed);
    assert!(reader.await.unwrap() > 0);
    let mut saved = HashSet::new();
    for id in ids {
        let product = shop.read(id).await;
        let words = support::text(&product["description"]);
        saved.extend(words.split_whitespace().map(|word| (id, word.to_owned())));
    }
    assert_eq!(saved, accepted);
    // Otherwise, the test did not race.
    assert!((50..1000).contains(&saved.len()), "{}", saved.len());
}
