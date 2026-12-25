//! Many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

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
    // Callers wait in turn, and never for each other.
    sqlx::raw_sql("SELECT pg_stat_force_next_flush()")
        .execute(&db)
        .await
        .unwrap();
    let deadlocks: i64 = sqlx::query_scalar(
        "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(deadlocks, 0);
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

/// Each round adds a choice and raises the limit, and then tries to take both back.
async fn change_rules(shop: &Shop, [material, weight]: [i64; 2], round: &AtomicI64) -> [usize; 2] {
    let name = |n: i64| json!({"code": format!("c{n}"), "name": format!("C{n}")});
    let (mut choices, mut max) = (vec![name(0)], 0);
    let mut taken_back = [0, 0];
    for n in 1..=60 {
        let mut more = choices.clone();
        more.push(name(n));
        let add = json!({"choices": more});
        shop.edit_attribute(material, add).await.unwrap();
        let raise = json!({"max": n.to_string()});
        shop.edit_attribute(weight, raise).await.unwrap();
        round.store(n, Ordering::Relaxed);
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        match shop
            .edit_attribute(material, json!({"choices": choices}))
            .await
        {
            Ok(_) => taken_back[0] += 1,
            refused => {
                assert_eq!(support::problems(refused)[0].1, "in_use");
                choices = more;
            }
        }
        match shop
            .edit_attribute(weight, json!({"max": max.to_string()}))
            .await
        {
            Ok(_) => taken_back[1] += 1,
            refused => {
                assert_eq!(support::problems(refused)[0].1, "in_use");
                max = n;
            }
        }
    }
    taken_back
}

#[sqlx::test]
async fn no_value_breaks_a_rule_that_changes(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let choices = json!([{"code": "c0", "name": "C0"}]);
    let material = json!({"code": "material", "name": "M", "owner": "product", "kind": "choice", "choices": choices});
    let weight =
        json!({"code": "weight", "name": "W", "owner": "variant", "kind": "number", "max": "0"});
    let ids = [
        shop.add_attribute(material).await.unwrap().id,
        shop.add_attribute(weight).await.unwrap().id,
    ];
    let round = Arc::new(AtomicI64::new(0));
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let (shop, round) = (Arc::clone(&shop), Arc::clone(&round));
            tokio::spawn(async move {
                let (mut refused, mut n) = (0, 0);
                while n < 100 {
                    // A few use what is new. Otherwise, nothing could be taken back.
                    let new = round.load(Ordering::Relaxed);
                    let choice = if (n + worker) % 25 == 0 { new } else { 0 };
                    let weight = if (n + worker) % 25 == 12 { new } else { 0 };
                    let product = json!({
                        "name": "P", "attributes": {"material": format!("c{choice}")},
                        "variants": [{
                            "sku": format!("{worker}-{n}"),
                            "attributes": {"weight": weight.to_string()},
                        }],
                    });
                    match shop.create(product).await {
                        Ok(_) => n += 1,
                        error => {
                            support::problems(error);
                            refused += 1;
                        }
                    }
                }
                refused
            })
        })
        .collect();
    let taken_back = change_rules(&shop, ids, &round).await;
    let mut refused = 0;
    for worker in workers {
        refused += worker.await.unwrap();
    }
    let broken: (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE
             NOT EXISTS (SELECT FROM catalog.attribute a, jsonb_array_elements(a.choices) c
                 WHERE a.code = 'material' AND c->>'code' = p.attributes->>'material')
             OR (v.attributes->>'weight')::numeric
                 > (SELECT max FROM catalog.attribute WHERE code = 'weight'))
         FROM catalog.product p JOIN catalog.variant v ON v.product_id = p.id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(broken, (1000, 0));
    println!("taken back: {taken_back:?} of 60, refused saves: {refused}");
    // Otherwise, the test did not race.
    assert!(taken_back.iter().all(|count| (1..60).contains(count)));
}
