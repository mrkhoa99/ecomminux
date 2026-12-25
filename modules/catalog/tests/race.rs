//! Many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use catalog::api::{AddCategory, DeleteCategory, EditProduct, MoveCategory, PlaceProducts};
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

/// A few numbers that are different in each run of a caller, but the same in each run of the test.
fn random(state: &mut u64, below: usize) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    usize::try_from(*state >> 33).unwrap() % below
}

#[sqlx::test]
async fn random_moves_keep_a_tree(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut ids = Vec::new();
    for n in 0..12 {
        let add = json!({"name": format!("C{n}")});
        ids.push(shop.run::<AddCategory>(add).await.unwrap().id);
    }
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                let (mut state, mut moved) = (worker + 1, 0);
                for n in 0..100 {
                    let id = ids[random(&mut state, 12)];
                    let parent = ids.get(random(&mut state, 13)).map(ToString::to_string);
                    let to = json!({"id": id.to_string(), "parent": parent, "position": "first"});
                    match shop.run::<MoveCategory>(to).await {
                        Ok(_) => moved += 1,
                        error => {
                            let problems = support::problems(error);
                            assert!(["invalid", "too_deep"].contains(&problems[0].1));
                        }
                    }
                    if n % 10 == 0 {
                        // A new one inside, which somebody deletes, perhaps while another adds to it.
                        let name = format!("T{worker}-{n}");
                        let add = json!({"name": name, "parent": id.to_string()});
                        if let Ok(new) = shop.run::<AddCategory>(add).await {
                            let new = json!({"id": new.id.to_string()});
                            shop.run::<DeleteCategory>(new).await.unwrap();
                        }
                    }
                }
                moved
            })
        })
        .collect();
    let mut moved = 0;
    for worker in workers {
        moved += worker.await.unwrap();
    }
    assert!((100..1000).contains(&moved), "{moved}");
    // The tree is read from the top, so a loop would be missing in it.
    let tree = shop.get("/categories").await;
    let mut left: Vec<_> = tree["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| support::number(&c["id"]))
        .collect();
    left.sort_unstable();
    assert_eq!(left, ids);
}

async fn put(shop: &Shop, category: i64, mut json: Value) {
    json["id"] = json!(category.to_string());
    shop.run::<PlaceProducts>(json).await.unwrap();
}

#[sqlx::test]
async fn no_placed_product_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'active' FROM generate_series(1, 500)",
    )
    .execute(&db)
    .await
    .unwrap();
    let id = shop
        .run::<AddCategory>(json!({"name": "C"}))
        .await
        .unwrap()
        .id;
    put(&shop, id, json!({"put": ["500"]})).await;
    let workers: Vec<_> = (0..10_i64)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                // Each caller has its own 40 products, and all want the same spot.
                let own: Vec<_> = (1..=40).map(|n| (worker * 40 + n).to_string()).collect();
                for pair in own.chunks(2) {
                    put(&shop, id, json!({"put": pair, "after": "500"})).await;
                    put(&shop, id, json!({"put": [pair[0]], "position": "first"})).await;
                    put(&shop, id, json!({"remove": [pair[1]]})).await;
                }
            })
        })
        .collect();
    for worker in workers {
        worker.await.unwrap();
    }
    let mut saved: Vec<i64> =
        sqlx::query_scalar("SELECT product_id FROM catalog.category_product ORDER BY place")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(saved.pop(), Some(500));
    // The products of one caller were each put first, so they are in the opposite order.
    for worker in 0..10 {
        let own = saved.iter().copied().filter(|p| (p - 1) / 40 == worker);
        let expected = (0..20).rev().map(|n| worker * 40 + n * 2 + 1);
        assert!(own.eq(expected), "{worker}: {saved:?}");
    }
    assert_eq!(saved.len(), 200);
}

#[sqlx::test]
async fn nothing_points_to_a_deleted_category(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.create(support::book("B")).await.unwrap();
    let (mut kept, mut gone) = (0, 0);
    for n in 0..60 {
        let id = shop
            .run::<AddCategory>(json!({"name": n.to_string()}))
            .await
            .unwrap()
            .id;
        let id = json!(id.to_string());
        let (delete, add, put) = tokio::join!(
            shop.run::<DeleteCategory>(json!({"id": id})),
            shop.run::<AddCategory>(json!({"name": "Inside", "parent": id})),
            shop.run::<PlaceProducts>(json!({"id": id, "put": ["1"]})),
        );
        if let Err(error) = &delete {
            assert_eq!(error.kind(), "invalid_input");
        }
        if delete.is_ok() {
            assert_eq!(support::problems(add), [("parent".to_owned(), "unknown")]);
            gone += 1;
        } else {
            add.unwrap();
            kept += 1;
        }
        assert!(put.is_ok() || put.unwrap_err().kind() == "not_found");
    }
    println!("kept {kept}, deleted {gone}");
    let tree = shop.get("/categories").await;
    assert_eq!(tree["items"].as_array().unwrap().len(), kept * 2);
}
