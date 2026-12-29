//! Many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use catalog::api::{
    AddCategory, AddLanguage, AddMarket, AddProductType, DeleteCategory, EditCategory,
    EditLanguage, EditMarket, EditProduct, EditProductType, MoveCategory, PlaceProducts,
    RemoveLanguage, SetImages, SetOffers, SetSpecialValues, TranslateAttribute, TranslateCategory,
    TranslateWords,
};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, shop};

/// The callers never waited for each other in a circle. Their answers do not show it, because such a command runs again.
async fn no_deadlocks(db: &PgPool) {
    // Always the same connection, because it ends all others.
    let mut own = db.acquire().await.unwrap();
    // A connection may count its deadlocks much later, but always before it ends.
    let end = "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
         WHERE datname = current_database() AND pid <> pg_backend_pid()
             AND backend_type = 'client backend'";
    let all_ended = async {
        while sqlx::query_scalar::<_, i64>(end)
            .fetch_one(&mut *own)
            .await
            .unwrap()
            > 0
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, all_ended).await.unwrap();
    let sql = "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()";
    let deadlocks: i64 = sqlx::query_scalar(sql).fetch_one(&mut *own).await.unwrap();
    assert_eq!(deadlocks, 0);
}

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
    no_deadlocks(&db).await;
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

/// It waits for the first product before it takes the second one, as every command does. Otherwise it could wait in a circle with one
/// that changes the same products.
#[sqlx::test]
async fn placed_products_are_locked_in_the_order_of_their_ids(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'active' FROM generate_series(1, 2)",
    )
    .execute(&db)
    .await
    .unwrap();
    let id = shop
        .run::<AddCategory>(json!({"name": "C"}))
        .await
        .unwrap()
        .id;
    let take = "SELECT FROM catalog.product WHERE id = $1 FOR UPDATE";
    for field in ["put", "remove"] {
        let mut other = db.begin().await.unwrap();
        sqlx::query(take)
            .bind(1_i64)
            .execute(&mut *other)
            .await
            .unwrap();
        let caller = {
            let shop = Arc::clone(&shop);
            // The last product is named first.
            tokio::spawn(async move { put(&shop, id, json!({field: ["2", "1"]})).await })
        };
        let waiting = "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'";
        let wait = async {
            while sqlx::query_scalar::<_, i64>(waiting)
                .fetch_one(&db)
                .await
                .unwrap()
                == 0
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let limit = Duration::from_secs(5);
        assert!(
            tokio::time::timeout(limit, wait).await.is_ok(),
            "{field} does not wait"
        );
        let short = sqlx::raw_sql("SET LOCAL lock_timeout = '300ms'");
        short.execute(&mut *other).await.unwrap();
        let second = sqlx::query(take).bind(2_i64).execute(&mut *other).await;
        assert!(second.is_ok(), "{field}: {second:?}");
        other.rollback().await.unwrap();
        caller.await.unwrap();
    }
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

#[sqlx::test]
async fn a_country_goes_to_one_of_ten_markets(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let countries = ["DE", "FR", "IT", "ES", "JP", "US", "GB", "VN", "PL", "SE"];
    for n in 0..10 {
        let market = json!({"code": format!("m{n}"), "name": "M", "currency": "EUR"});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    let workers: Vec<_> = (1..=10)
        .map(|market| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut own = Vec::new();
                for country in countries {
                    own.push(country);
                    let edit = json!({
                        "id": market.to_string(), "version": (own.len()).to_string(), "countries": own,
                    });
                    let edited = shop.run::<EditMarket>(edit).await;
                    if edited.is_err() {
                        let found = support::problems(edited);
                        assert_eq!(found, [(format!("countries[{}]", own.len() - 1), "taken")]);
                        own.pop();
                    }
                }
            })
        })
        .collect();
    for worker in workers {
        worker.await.unwrap();
    }
    let sql = "SELECT unnest(countries) c FROM catalog.market ORDER BY c";
    let saved: Vec<String> = sqlx::query_scalar(sql).fetch_all(&db).await.unwrap();
    let mut expected = countries.to_vec();
    expected.sort_unstable();
    assert_eq!(saved, expected);
}

#[sqlx::test]
async fn callers_with_the_same_offers_do_not_block_each_other(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'active' FROM generate_series(1, 200);
         INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         VALUES ('m', 'M', 'EUR', '{}', true, true);",
    )
    .execute(&db)
    .await
    .unwrap();
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut changed = 0;
                for n in 0..30 {
                    // The same products for all. Every second caller has them in the other order.
                    let mut products: Vec<_> = (1..=200).map(|id| id.to_string()).collect();
                    if worker % 2 == 0 {
                        products.reverse();
                    }
                    let offered = ["yes", "no", "default"][(n + worker) % 3];
                    let json = json!({"market": "1", "products": products, "offered": offered});
                    changed += i64::from(shop.run::<SetOffers>(json).await.unwrap().changed);
                }
                changed
            })
        })
        .collect();
    let mut changed = 0;
    for worker in workers {
        changed += worker.await.unwrap();
    }
    let sql = "SELECT count(*) FROM kernel.change WHERE action = 'offers_changed'";
    let recorded: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
    assert_eq!(recorded, changed);
    // The command would try again, so a deadlock is only slow.
    no_deadlocks(&db).await;
}

#[sqlx::test]
async fn no_offer_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'active' FROM generate_series(1, 20);
         INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         VALUES ('m', 'M', 'EUR', '{}', true, true);
         INSERT INTO catalog.channel (market_id, code, name, open)
         SELECT 1, 'c' || n, 'C', true FROM generate_series(1, 10) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    let workers: Vec<_> = (1..=10_u64)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let (mut state, mut changed) = (worker, 0);
                let mut last = HashMap::new();
                for _ in 0..100 {
                    // All callers use the same products, each in another order and for its own channel.
                    let products: HashSet<_> = (0..5).map(|_| random(&mut state, 20) + 1).collect();
                    let offered = ["yes", "no"][random(&mut state, 2)];
                    last.extend(products.iter().map(|product| (*product, offered)));
                    let products: Vec<_> = products.iter().map(ToString::to_string).collect();
                    let json = json!({
                        "channel": format!("c{worker}"), "products": products, "offered": offered,
                    });
                    changed += shop.run::<SetOffers>(json).await.unwrap().changed;
                }
                (worker, last, changed)
            })
        })
        .collect();
    let mut changed = 0;
    for worker in workers {
        let (channel, expected, count) = worker.await.unwrap();
        changed += i64::from(count);
        let saved: Vec<(i64, bool)> = sqlx::query_as(
            "SELECT product_id, offered FROM catalog.channel_product WHERE channel_id = $1",
        )
        .bind(i64::try_from(channel).unwrap())
        .fetch_all(&db)
        .await
        .unwrap();
        assert_eq!(saved.len(), expected.len());
        for (product, offered) in saved {
            let expected = expected[&usize::try_from(product).unwrap()] == "yes";
            assert_eq!(offered, expected);
        }
    }
    let sql = "SELECT count(*) FROM kernel.change WHERE action = 'offers_changed'";
    let recorded: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
    assert_eq!(recorded, changed);
}

#[sqlx::test]
async fn one_of_ten_types_gets_a_name(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for n in 0..20 {
        let workers: Vec<_> = (0..10)
            .map(|_| {
                let shop = Arc::clone(&shop);
                let json = json!({"name": format!("Type {n}")});
                tokio::spawn(async move { shop.run::<AddProductType>(json).await })
            })
            .collect();
        let mut made = 0;
        for worker in workers {
            match worker.await.unwrap() {
                Ok(_) => made += 1,
                error => assert_eq!(support::problems(error), [support::field("name", "taken")]),
            }
        }
        assert_eq!(made, 1);
    }
}

#[sqlx::test]
async fn no_product_has_a_value_that_its_type_does_not_have(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for code in ["sole", "material"] {
        let json = json!({"code": code, "name": code, "owner": "product", "kind": "text"});
        shop.add_attribute(json).await.unwrap();
    }
    let shoes = json!({"name": "Shoes", "attributes": ["material"]});
    let mut saved = shop.run::<AddProductType>(shoes).await.unwrap();
    // How often the attribute was added. Each time, one product may use it.
    let (round, stop) = (
        Arc::new(AtomicI64::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let (shop, round) = (Arc::clone(&shop), Arc::clone(&round));
            tokio::spawn(async move {
                let (mut refused, mut n) = (0, 0);
                while n < 100 {
                    // If the other caller fails, this one could wait for the sole for ever.
                    assert!(refused < 10_000);
                    let mut json = json!({
                        "name": "P", "type": saved.id.to_string(),
                        "attributes": {"material": "m"}, "variants": [{"sku": format!("{worker}-{n}")}],
                    });
                    if (n + worker) % 25 == 0 {
                        json["attributes"]["sole"] = json!(round.load(Ordering::Relaxed).to_string());
                    }
                    match shop.create(json).await {
                        Ok(_) => n += 1,
                        error => {
                            let wrong = support::problems(error);
                            assert_eq!(wrong, [support::field("attributes.sole", "unknown")]);
                            refused += 1;
                        }
                    }
                }
                refused
            })
        })
        .collect();
    let changer = {
        let (shop, round, stop) = (Arc::clone(&shop), Arc::clone(&round), Arc::clone(&stop));
        let db = db.clone();
        tokio::spawn(async move {
            let (mut taken_out, mut in_use, mut leaked) = (0, 0, 0);
            while !stop.load(Ordering::Relaxed) {
                for attributes in [json!(["material", "sole"]), json!(["material"])] {
                    let takes_out = attributes.as_array().unwrap().len() == 1;
                    let json = json!({
                        "id": saved.id.to_string(), "version": json!(saved.version).to_string(), "attributes": attributes,
                    });
                    match shop.run::<EditProductType>(json).await {
                        Ok(new) => {
                            saved = new;
                            taken_out += i32::from(takes_out);
                        }
                        error => {
                            let wrong = support::problems(error);
                            assert_eq!(wrong, [support::field("attributes", "in_use")]);
                            in_use += 1;
                            // Staff remove the values, so that the next round starts empty.
                            sqlx::raw_sql(
                                "UPDATE catalog.product SET attributes = attributes - 'sole'",
                            )
                            .execute(&db)
                            .await
                            .unwrap();
                        }
                    }
                    round.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    if takes_out {
                        // Now, before the next round hides it. Nobody can have a value until the type has the
                        // attribute again.
                        let sql = "SELECT count(*) FROM catalog.product p
                                   JOIN catalog.product_type t ON t.id = p.type_id
                                   WHERE p.attributes ? 'sole' AND NOT 'sole' = ANY (t.attributes)";
                        let count: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
                        leaked += count;
                    }
                }
            }
            (taken_out, in_use, leaked)
        })
    };
    let mut refused = 0;
    for worker in workers {
        refused += worker.await.unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    let (taken_out, in_use, leaked) = changer.await.unwrap();
    let broken: (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE EXISTS (
             SELECT FROM jsonb_object_keys(p.attributes) code WHERE code <> ALL (t.attributes)))
         FROM catalog.product p JOIN catalog.product_type t ON t.id = p.type_id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    println!(
        "taken out: {taken_out}, in use: {in_use}, refused saves: {refused}, leaked: {leaked}"
    );
    assert_eq!((broken, leaked), ((1000, 0), 0));
    // Otherwise, the test did not race.
    assert!(taken_out > 0 && in_use > 0 && refused > 0);
}

/// Adds the languages with these codes.
async fn add_languages(shop: &Shop, codes: &[&str]) {
    for code in codes {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
}

/// SC-003: 10 callers save special values, while others change rules. Each one has its own products.
#[sqlx::test]
async fn no_special_value_breaks_a_rule_that_changes(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR"});
    shop.run::<AddMarket>(market).await.unwrap();
    let choices = json!([{"code": "c0", "name": "C0"}]);
    let material = json!({"code": "material", "name": "M", "owner": "product", "kind": "choice", "choices": choices});
    let weight =
        json!({"code": "weight", "name": "W", "owner": "product", "kind": "number", "max": "0"});
    let ids = [
        shop.add_attribute(material).await.unwrap().id,
        shop.add_attribute(weight).await.unwrap().id,
    ];
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'P', '', 'draft' FROM generate_series(1, 1000)",
    )
    .execute(&db)
    .await
    .unwrap();
    let (round, stop) = (
        Arc::new(AtomicI64::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let workers: Vec<_> = (0..10_i64)
        .map(|worker| {
            let (shop, round, stop) = (Arc::clone(&shop), Arc::clone(&round), Arc::clone(&stop));
            tokio::spawn(async move {
                let (mut saved, mut refused) = (0, 0);
                for product in worker * 100 + 1..=worker * 100 + 100 {
                    // Not all at once, so that the rules have time to change.
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let n = round.load(Ordering::Relaxed);
                    let attributes = match product % 3 {
                        0 => json!({"material": format!("c{n}")}),
                        1 => json!({"weight": n.to_string()}),
                        _ => json!({"weight": "0"}),
                    };
                    let json =
                        json!({"id": product.to_string(), "market": "1", "attributes": attributes});
                    match shop.run::<SetSpecialValues>(json).await {
                        Ok(_) => saved += 1,
                        error => {
                            assert_eq!(support::problems(error).len(), 1);
                            refused += 1;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                (saved, refused)
            })
        })
        .collect();
    let taken_back = change_rules(&shop, ids, &round).await;
    stop.store(true, Ordering::Relaxed);
    let (mut saved, mut refused) = (0, 0);
    for worker in workers {
        let (more, less) = worker.await.unwrap();
        saved += more;
        refused += less;
    }
    let (rows, broken): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE (s.attributes->>'weight')::numeric > w.max
             OR s.attributes ? 'material' AND NOT EXISTS (
                 SELECT FROM jsonb_array_elements(m.choices) c
                 WHERE c->>'code' = s.attributes->>'material'))
         FROM catalog.special_value s, catalog.attribute w, catalog.attribute m
         WHERE w.code = 'weight' AND m.code = 'material'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    println!("saved: {saved}, refused: {refused}, taken back: {taken_back:?}");
    assert_eq!((rows, broken), (saved, 0));
    // Otherwise, the test did not race. On a busy computer, one of the two rules can be taken back
    // each time, so they count together.
    let taken_back: usize = taken_back.iter().sum();
    assert!(saved > 100 && refused > 0 && (1..120).contains(&taken_back));
}

/// 10 callers count together in one place, and sometimes take the value back.
#[sqlx::test]
async fn no_special_value_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.create(support::book("B")).await.unwrap();
    add_languages(&shop, &["en", "fr"]).await;
    let workers: Vec<_> = (0..10)
        .map(|_| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut saved = Vec::new();
                while saved.len() < 20 {
                    let list = shop.get("/products/1/special-values?language=fr").await;
                    let old = &list["items"][0];
                    let count = old["name"].as_str().map_or(0, |name| name.parse().unwrap());
                    let new = if count == 7 { 0 } else { count + 1 };
                    let name = if new == 0 {
                        String::new()
                    } else {
                        new.to_string()
                    };
                    let json = json!({
                        "id": "1", "language": "fr", "version": old["version"], "name": name,
                    });
                    match shop.run::<SetSpecialValues>(json).await {
                        Ok(_) => saved.push(new),
                        Err(error) => assert_eq!(error.kind(), "conflict"),
                    }
                }
                saved
            })
        })
        .collect();
    let mut all = Vec::new();
    for worker in workers {
        all.extend(worker.await.unwrap());
    }
    // Every number from 0 to 7 comes equally often, because no change was built on an old one.
    assert_eq!(all.len(), 200);
    for n in 0..8 {
        assert_eq!(all.iter().filter(|saved| **saved == n).count(), 25, "{n}");
    }
    let changes = shop.changes(1).await;
    assert_eq!(changes.len(), 201);
}

/// Languages are removed and become the main one, while values are saved in them.
#[sqlx::test]
async fn no_value_is_in_a_language_that_is_gone(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for n in 0..5 {
        shop.create(support::book(&format!("{n}"))).await.unwrap();
    }
    add_languages(&shop, &["en", "fr"]).await;
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (1..=5)
        .map(|product: i64| {
            let (shop, stop) = (Arc::clone(&shop), Arc::clone(&stop));
            tokio::spawn(async move {
                let (mut saved, mut refused) = (0, 0);
                while !stop.load(Ordering::Relaxed) {
                    let mut json =
                        json!({"id": product.to_string(), "language": "fr", "name": "x"});
                    match shop.run::<SetSpecialValues>(json.clone()).await {
                        Ok(new) => {
                            saved += 1;
                            json["version"] = json!(json!(new.version).to_string());
                            json["name"] = json!("");
                            shop.run::<SetSpecialValues>(json).await.unwrap();
                        }
                        error => {
                            // It is gone, or the main one, which needs a place.
                            let wrong = support::problems(error);
                            assert_eq!(wrong.len(), 1);
                            assert_eq!(wrong[0].0, "language");
                            refused += 1;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(3)).await;
                }
                (saved, refused)
            })
        })
        .collect();
    let (mut removed, mut main, mut in_use) = (0, 0, 0);
    let mut n = 0;
    // On a busy computer, it can take longer until each of them has happened.
    while n < 150 || (n < 5000 && [removed, main, in_use].contains(&0)) {
        n += 1;
        let list = shop.get("/languages").await;
        let items = list["items"].as_array().unwrap();
        let find = |code: &str| items.iter().find(|item| item["code"] == code).cloned();
        let (en, fr) = (find("en").unwrap(), find("fr"));
        let edit = |language: &Value| {
            let json = json!({"id": language["id"], "version": language["version"], "main": true});
            shop.run::<EditLanguage>(json)
        };
        let Some(fr) = fr else {
            add_languages(&shop, &["fr"]).await;
            continue;
        };
        let result = if en["main"] == json!(false) {
            edit(&en).await.unwrap();
            continue;
        } else if n % 2 == 0 {
            let json = json!({"id": fr["id"]});
            let result = shop.run::<RemoveLanguage>(json).await;
            result.map(|_| removed += 1)
        } else {
            edit(&fr).await.map(|_| main += 1)
        };
        if let Err(error) = result {
            // Never an error of the database, which would mean that a check was too late.
            assert_eq!(support::problems::<()>(Err(error))[0].1, "in_use");
            in_use += 1;
        }
        let wrong: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM catalog.special_value s JOIN catalog.language l
             ON l.id = s.language_id WHERE l.main",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(wrong, 0);
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    stop.store(true, Ordering::Relaxed);
    let (mut saved, mut refused) = (0, 0);
    for worker in workers {
        let (more, less) = worker.await.unwrap();
        saved += more;
        refused += less;
    }
    println!(
        "saved: {saved}, refused: {refused}, removed: {removed}, main: {main}, in use: {in_use}"
    );
    assert!(
        [saved, refused, removed, main, in_use]
            .iter()
            .all(|n| *n > 0)
    );
}

/// A product changes its type while it gets a special value that the new type does not have.
#[sqlx::test]
async fn no_special_value_is_missing_in_the_type(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR"});
    shop.run::<AddMarket>(market).await.unwrap();
    let sole = json!({"code": "sole", "name": "Sole", "owner": "product", "kind": "text"});
    shop.add_attribute(sole).await.unwrap();
    for (name, attributes) in [("Shoes", json!(["sole"])), ("Hats", json!([]))] {
        let json = json!({"name": name, "attributes": attributes});
        shop.run::<AddProductType>(json).await.unwrap();
    }
    let mut results = [0, 0];
    for n in 0..100 {
        let mut shoe = support::book(&format!("{n}"));
        shoe["type"] = json!("1");
        let id = shop.create(shoe).await.unwrap().id.to_string();
        let hat = json!({"id": id, "version": "1", "type": "2"});
        let sole = json!({"id": id, "market": "1", "attributes": {"sole": "rubber"}});
        let (one, two) = (Arc::clone(&shop), Arc::clone(&shop));
        let edit = tokio::spawn(async move { one.run::<EditProduct>(hat).await.is_ok() });
        let set = tokio::spawn(async move { two.run::<SetSpecialValues>(sole).await.is_ok() });
        let (edited, was_set) = (edit.await.unwrap(), set.await.unwrap());
        assert_ne!(edited, was_set, "{n}");
        results[usize::from(edited)] += 1;
    }
    println!("special values first, types first: {results:?}");
    assert!(results.iter().all(|n| *n > 0), "{results:?}");
}

/// SC-003: callers translate, while choices, categories and languages go away.
#[sqlx::test]
async fn no_translation_belongs_to_something_that_is_gone(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    add_languages(&shop, &["en", "fr", "de"]).await;
    let choice = |n: i64| json!({"code": format!("c{n}"), "name": format!("C{n}")});
    let material = json!({"code": "material", "name": "M", "owner": "product", "kind": "choice", "choices": [choice(0)]});
    shop.add_attribute(material).await.unwrap();
    let (round, stop) = (
        Arc::new(AtomicI64::new(1)),
        Arc::new(AtomicBool::new(false)),
    );
    let add = async |n: i64| {
        let json = json!({"name": format!("Category {n}")});
        shop.run::<AddCategory>(json).await.unwrap().id
    };
    let mut category = add(0).await;
    round.store(category, Ordering::Relaxed);
    // The first word of each result says what was translated, and the second whether it was saved.
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let (shop, round, stop) = (Arc::clone(&shop), Arc::clone(&round), Arc::clone(&stop));
            tokio::spawn(async move {
                let mut counts = [[0; 2]; 3];
                let language = ["fr", "de"][worker / 3 % 2];
                while !stop.load(Ordering::Relaxed) {
                    let kind = worker % 3;
                    let n = round.load(Ordering::Relaxed);
                    let result = match kind {
                        0 => {
                            let json =
                                json!({"id": n.to_string(), "language": language, "name": "x"});
                            shop.run::<TranslateCategory>(json).await.map(|_| ())
                        }
                        1 => {
                            let list = shop.get("/attributes/1/translations").await;
                            let items = list["items"].as_array().unwrap();
                            let mut own = items.iter().filter(|i| i["language"] == language);
                            let version = own.next().map(|item| item["version"].clone());
                            let choices = json!({format!("c{n}"): "x"});
                            let json = json!({
                                "id": "1", "language": language, "version": version,
                                "choices": choices,
                            });
                            shop.run::<TranslateAttribute>(json).await.map(|_| ())
                        }
                        _ => {
                            let word =
                                |n: i64| json!({"option": format!("{worker} {n}"), "text": "x"});
                            let json = json!({"language": language, "words": [word(n)]});
                            shop.run::<TranslateWords>(json).await.map(|_| ())
                        }
                    };
                    match result {
                        Ok(()) => counts[kind][0] += 1,
                        // Never an error of the database, which would mean that a check was too late.
                        Err(CommandError::Conflict(_) | CommandError::NotFound(_)) => {
                            counts[kind][1] += 1;
                        }
                        error => {
                            let wrong = support::problems(error);
                            assert!(
                                wrong[0].0 == "language" || wrong[0].0.starts_with("choices."),
                                "{wrong:?}"
                            );
                            counts[kind][1] += 1;
                        }
                    }
                    // Long enough that both languages are sometimes free.
                    let wait = 10 + 3 * worker as u64;
                    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                }
                counts
            })
        })
        .collect();
    let (mut removed, mut in_use, mut main) = (0, 0, 0);
    let mut n = 0;
    // On a busy computer, it can take longer until each of them has happened.
    while n < 100 || (n < 2000 && [removed, in_use, main].contains(&0)) {
        n += 1;
        let old = category;
        category = add(n).await;
        // The choice with this number replaces the one before.
        shop.edit_attribute(1, json!({"choices": [choice(category)]}))
            .await
            .unwrap();
        round.store(category, Ordering::Relaxed);
        let json = json!({"id": old.to_string()});
        shop.run::<DeleteCategory>(json).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;

        let list = shop.get("/languages").await;
        // Almost always, something is translated into both languages, so make them free first.
        sqlx::raw_sql(
            "DELETE FROM catalog.word; DELETE FROM catalog.category_label;
             DELETE FROM catalog.attribute_label;",
        )
        .execute(&db)
        .await
        .unwrap();
        let items = list["items"].as_array().unwrap();
        let find = |code: &str| items.iter().find(|item| item["code"] == code).cloned();
        let make_main = |language: Value| {
            let json = json!({"id": language["id"], "version": language["version"], "main": true});
            shop.run::<EditLanguage>(json)
        };
        let result = match (find("en").unwrap(), find("de")) {
            (en, _) if en["main"] == json!(false) => make_main(en).await.map(|_| ()),
            (_, None) => {
                add_languages(&shop, &["de"]).await;
                Ok(())
            }
            (_, Some(de)) if n % 2 == 0 => {
                let json = json!({"id": de["id"]});
                let result = shop.run::<RemoveLanguage>(json).await;
                result.map(|_| removed += 1)
            }
            _ => make_main(find("fr").unwrap()).await.map(|_| main += 1),
        };
        if let Err(error) = result {
            assert_eq!(support::problems::<()>(Err(error))[0].1, "in_use");
            in_use += 1;
        }
        let wrong: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM (
                     SELECT language_id FROM catalog.category_label
                     UNION ALL SELECT language_id FROM catalog.attribute_label
                     UNION ALL SELECT language_id FROM catalog.word) t
                 JOIN catalog.language l ON l.id = t.language_id WHERE l.main)
             + (SELECT count(*) FROM catalog.attribute_label t
                 JOIN catalog.attribute a ON a.id = t.attribute_id,
                 jsonb_object_keys(t.choices) AS own (choice)
                 WHERE NOT a.choices @> jsonb_build_array(jsonb_build_object('code', own.choice)))",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(wrong, 0);
    }
    stop.store(true, Ordering::Relaxed);
    let mut counts = [[0; 2]; 3];
    for worker in workers {
        for (all, own) in counts.iter_mut().zip(worker.await.unwrap()) {
            all[0] += own[0];
            all[1] += own[1];
        }
    }
    println!("saved and refused: {counts:?}, removed: {removed}, in use: {in_use}, main: {main}");
    assert!(counts.iter().flatten().all(|n| *n > 0), "{counts:?}");
    assert!([removed, in_use, main].iter().all(|n| *n > 0));
}

/// 10 callers count together in one translation of each kind, and sometimes take it back. Others edit
/// the main texts, and must never be refused.
#[sqlx::test]
async fn no_translation_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    add_languages(&shop, &["en", "fr"]).await;
    let json = json!({"name": "Shoes"});
    shop.run::<AddCategory>(json).await.unwrap();
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    shop.add_attribute(care).await.unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let editor = {
        let (shop, stop) = (Arc::clone(&shop), Arc::clone(&stop));
        tokio::spawn(async move {
            let mut n = 0;
            while !stop.load(Ordering::Relaxed) {
                n += 1;
                let name = json!({"name": format!("Name {n}")});
                shop.edit_attribute(1, name.clone()).await.unwrap();
                let version = shop.get("/categories/1").await["version"].clone();
                let json = json!({"id": "1", "version": version, "name": name["name"]});
                shop.run::<EditCategory>(json).await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
            n
        })
    };
    let workers: Vec<_> = (0..10)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut all = Vec::new();
                for kind in 0..3 {
                    let mut saved = Vec::new();
                    while saved.len() < 20 {
                        let address = [
                            "/categories/1/translations",
                            "/attributes/1/translations",
                            "/words?language=fr",
                        ][kind];
                        let list = shop.get(address).await;
                        let items = list["items"].as_array().unwrap();
                        let old = items.first().cloned().unwrap_or_default();
                        let text = old["name"].as_str().or(old["text"].as_str());
                        let count = text.map_or(0, |text| text.parse().unwrap());
                        let new = if count == 7 { 0 } else { count + 1 };
                        let text = if new == 0 {
                            String::new()
                        } else {
                            new.to_string()
                        };
                        let label = json!({
                            "id": "1", "language": "fr", "version": old["version"], "name": text,
                        });
                        let result = match kind {
                            0 => shop.run::<TranslateCategory>(label).await.map(|_| ()),
                            1 => shop.run::<TranslateAttribute>(label).await.map(|_| ()),
                            _ => {
                                // Both words always change together, but not in the same order.
                                let word = |option: &str| {
                                    let own = items.iter().find(|item| item["option"] == option);
                                    let version = own.map(|own| own["version"].clone());
                                    json!({"option": option, "text": text, "version": version})
                                };
                                let mut words = [word("a"), word("b")];
                                if worker % 2 == 0 {
                                    words.reverse();
                                }
                                let json = json!({"language": "fr", "words": words});
                                shop.run::<TranslateWords>(json).await.map(|_| ())
                            }
                        };
                        match result {
                            Ok(()) => saved.push(new),
                            Err(error) => assert_eq!(error.kind(), "conflict"),
                        }
                    }
                    all.push(saved);
                }
                all
            })
        })
        .collect();
    let mut counts = [[0; 8]; 3];
    for worker in workers {
        for (kind, saved) in worker.await.unwrap().into_iter().enumerate() {
            for n in saved {
                counts[kind][n] += 1;
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    let edits = editor.await.unwrap();
    // Every number comes equally often, because no change was built on an old one.
    assert_eq!(counts, [[25; 8]; 3]);
    assert!(edits > 10, "{edits}");
}

/// 10 callers count together in the text of an image and move it. Others edit the product, and must
/// never be refused.
#[sqlx::test]
async fn no_change_of_images_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.create(support::book("a")).await.unwrap().id;
    let files = [shop.photo().await, shop.photo().await].map(|file| file.to_string());
    let images = json!([{"file": files[0], "text": "0"}, {"file": files[1], "text": "0"}]);
    shop.set_images(id, images).await.unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let editor = {
        let (shop, stop) = (Arc::clone(&shop), Arc::clone(&stop));
        tokio::spawn(async move {
            let mut n = 0;
            while !stop.load(Ordering::Relaxed) {
                n += 1;
                let name = json!({"name": format!("Name {n}")});
                shop.edit(id, name).await.unwrap();
            }
            n
        })
    };
    let workers: Vec<_> = (0..10)
        .map(|_| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let (mut saved, mut refused) = (0, 0);
                while saved < 30 {
                    let read = shop.get(&format!("/products/{id}/images")).await;
                    let mut items = read["items"].as_array().unwrap().clone();
                    items.reverse();
                    let images = items.iter().map(|image| {
                        let count: i64 = image["text"].as_str().unwrap().parse().unwrap();
                        json!({"id": image["id"], "text": (count + 1).to_string()})
                    });
                    let images: Vec<_> = images.collect();
                    let json =
                        json!({"id": id.to_string(), "version": read["version"], "images": images});
                    match shop.run::<SetImages>(json).await {
                        Ok(_) => saved += 1,
                        Err(error) => {
                            assert_eq!(error.kind(), "conflict");
                            refused += 1;
                        }
                    }
                }
                refused
            })
        })
        .collect();
    let mut refused = 0;
    for worker in workers {
        refused += worker.await.unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    let edits = editor.await.unwrap();
    println!("refused: {refused}, edits: {edits}");
    let read = shop.get(&format!("/products/{id}/images")).await;
    assert_eq!(read["version"], "302");
    for image in read["items"].as_array().unwrap() {
        assert_eq!(image["text"], "300");
    }
    assert!(refused > 0 && edits > 10, "{refused} {edits}");
}

/// SC-003: callers change images, while option values and languages go away and files are cleaned.
#[sqlx::test]
async fn no_image_points_to_something_that_is_gone(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    add_languages(&shop, &["en", "de"]).await;
    let mut products = Vec::new();
    for n in 0..3 {
        let product = json!({
            "name": "Shirt", "options": [{"name": "Colour", "values": ["Red", "Blue"]}],
            "variants": [{"sku": format!("{n}"), "values": {"Colour": "Red"}}],
        });
        products.push(shop.create(product).await.unwrap().id);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (0..10_u64)
        .map(|worker| {
            let (shop, stop) = (Arc::clone(&shop), Arc::clone(&stop));
            let products = products.clone();
            tokio::spawn(async move {
                let mut state = worker + 1;
                // Saved, refused because of another change, and refused because something is gone.
                let mut counts = [0; 3];
                while !stop.load(Ordering::Relaxed) {
                    let id = products[random(&mut state, 3)];
                    let product = shop.read(id).await;
                    let values = product["options"][0]["values"].as_array().unwrap();
                    let value = &values[random(&mut state, values.len())]["id"];
                    let mut images: Vec<_> = product["images"]["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|image| json!({"id": image["id"]}))
                        .collect();
                    let place = random(&mut state, images.len() + 1);
                    images.rotate_left(place);
                    images.truncate(random(&mut state, 5));
                    let text = json!({"de": if random(&mut state, 3) == 0 { "Text" } else { "" }});
                    let mut new =
                        json!({"file": shop.photo().await.to_string(), "linked_to": [value]});
                    if random(&mut state, 2) == 0 {
                        new["translations"] = text;
                    }
                    images.push(new);
                    let version = &product["images"]["version"];
                    let json = json!({"id": id.to_string(), "version": version, "images": images});
                    match shop.run::<SetImages>(json).await {
                        Ok(_) => counts[0] += 1,
                        Err(CommandError::Conflict(_)) => counts[1] += 1,
                        error => {
                            for (_, code) in support::problems(error) {
                                // The clean-up below takes files that are only a moment old.
                                assert!(
                                    ["unknown", "invalid", "not_found"].contains(&code),
                                    "{code}"
                                );
                            }
                            counts[2] += 1;
                        }
                    }
                }
                counts
            })
        })
        .collect();
    let (mut removed, mut in_use, mut languages, mut cleaned) = (0, 0, 0, 0);
    for n in 0..150 {
        // The last colour goes away, and a new one comes.
        let id = products[n % 3];
        let mut options = shop.read(id).await["options"].clone();
        let values = options[0]["values"].as_array_mut().unwrap();
        values.pop();
        values.push(json!({"value": format!("Colour {n}")}));
        match shop.edit(id, json!({"options": options})).await {
            Ok(_) => removed += 1,
            error => {
                assert_eq!(support::problems(error), [("options".to_owned(), "in_use")]);
                in_use += 1;
                shop.set_images(id, json!([])).await.ok();
            }
        }
        if n % 5 == 0 {
            let list = shop.get("/languages").await;
            let german = &list["items"][1]["id"];
            match shop.run::<RemoveLanguage>(json!({"id": german})).await {
                Ok(_) => {
                    languages += 1;
                    add_languages(&shop, &["de"]).await;
                }
                error => assert_eq!(support::problems(error)[0].1, "in_use"),
            }
        }
        let old = "UPDATE kernel.file SET unused_since = 'epoch' WHERE unused_since IS NOT NULL
                   AND state = 'sent' AND id % 3 = 0";
        sqlx::query(old).execute(&db).await.unwrap();
        let files = shop.database.take_unused_files().await.unwrap();
        cleaned += files.len();
        let files: Vec<_> = files.iter().map(|file| file.id).collect();
        shop.database.forget_files(&files).await.unwrap();
        let wrong: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM catalog.product_image i
                     LEFT JOIN kernel.file f ON f.id = i.file_id AND f.state = 'sent' AND f.uses = 1
                     WHERE f.id IS NULL)
                 + (SELECT count(*) FROM kernel.file f WHERE uses > 0
                     AND NOT EXISTS (SELECT FROM catalog.product_image WHERE file_id = f.id))
                 + (SELECT count(*) FROM catalog.image_link l
                     JOIN catalog.product_image i ON i.id = l.image_id
                     JOIN catalog.option_value v ON v.id = l.value_id
                     JOIN catalog.product_option o ON o.id = v.option_id
                     WHERE o.product_id <> i.product_id)",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(wrong, 0);
    }
    stop.store(true, Ordering::Relaxed);
    let mut counts = [0; 3];
    for worker in workers {
        for (all, own) in counts.iter_mut().zip(worker.await.unwrap()) {
            *all += own;
        }
    }
    println!(
        "{counts:?}, values: {removed} removed, {in_use} in use, languages: {languages}, files: {cleaned}"
    );
    assert!(counts.iter().all(|n| *n > 0), "{counts:?}");
    assert!([removed, in_use, languages, cleaned].iter().all(|n| *n > 0));
}

/// SC-004 of bulk changes: 5 callers load overlapping files, and 5 others edit the same products by hand.
#[sqlx::test]
async fn loads_and_edits_do_not_lose_anything(db: PgPool) {
    const PRODUCTS: usize = 40;
    let shop = Arc::new(shop(&db).await);
    // Every third product was made by hand before, so all loads want to give it their key.
    for n in (0..PRODUCTS).step_by(3) {
        shop.create(support::book(&format!("s-{n}"))).await.unwrap();
    }
    let loads: Vec<_> = (0..5_u64)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut state = worker + 1;
                let mut all = [0; 4];
                for round in 0..12 {
                    let start = random(&mut state, PRODUCTS);
                    let line = |n: usize| {
                        let n = (start + n) % PRODUCTS;
                        json!({
                            "key": format!("k-{n}"), "name": format!("{worker} {round}"),
                            "variants": [{"sku": format!("s-{n}"), "barcode": format!("{worker} {round}")}],
                        })
                    };
                    let file: Vec<_> = (0..30).map(line).collect();
                    let (results, totals) = shop.load("erp", &file).await;
                    assert_eq!(totals[3], 0, "{results:?}");
                    for (sum, own) in all.iter_mut().zip(totals) {
                        *sum += own;
                    }
                }
                all
            })
        })
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let editors: Vec<_> = (0..5_u64)
        .map(|worker| {
            let (shop, stop, db) = (Arc::clone(&shop), Arc::clone(&stop), db.clone());
            tokio::spawn(async move {
                let mut state = worker + 100;
                let (mut saved, mut refused) = (0, 0);
                while !stop.load(Ordering::Relaxed) {
                    let sql = "SELECT id FROM catalog.product ORDER BY random() LIMIT 1";
                    let id: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
                    let _ = random(&mut state, 2);
                    let product = shop.read(id).await;
                    // It counts up in a field that no file has.
                    let count: i64 = product["description"]
                        .as_str()
                        .unwrap()
                        .parse()
                        .unwrap_or(0);
                    let edit = json!({
                        "id": id.to_string(), "version": product["version"],
                        "description": (count + 1).to_string(),
                    });
                    match shop.run::<EditProduct>(edit).await {
                        Ok(_) => saved += 1,
                        Err(error) => {
                            assert_eq!(error.kind(), "conflict");
                            refused += 1;
                        }
                    }
                }
                (saved, refused)
            })
        })
        .collect();
    let mut totals = [0; 4];
    for load in loads {
        for (sum, own) in totals.iter_mut().zip(load.await.unwrap()) {
            *sum += own;
        }
    }
    stop.store(true, Ordering::Relaxed);
    let (mut saved, mut refused) = (0, 0);
    for editor in editors {
        let (own_saved, own_refused) = editor.await.unwrap();
        saved += own_saved;
        refused += own_refused;
    }
    println!("loads: {totals:?}, edits: {saved} saved, {refused} refused");
    let by_hand = i64::try_from(PRODUCTS.div_ceil(3)).unwrap();
    let all = i64::try_from(PRODUCTS).unwrap();
    assert_eq!(totals[0], all - by_hand);
    assert!(totals[1] > 100 && saved > 50, "{totals:?} {saved}");
    let counts: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM catalog.product), (SELECT count(*) FROM catalog.variant),
             (SELECT count(*) FROM catalog.product_key),
             (SELECT sum(nullif(description, '')::bigint)::bigint FROM catalog.product),
             (SELECT count(*) FROM catalog.product p JOIN catalog.product_key k ON k.product_id = p.id
              JOIN catalog.variant v ON v.product_id = p.id
              WHERE v.sku = 's-' || substr(k.key, 3) AND v.barcode = p.name)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    // The last column: the name and the barcode are always from the same line.
    assert_eq!(counts, (all, all, all, saved, all));
}

/// SC-002 of loading places. The files say yes to some places, and staff change these and others.
#[sqlx::test]
async fn loads_and_staff_do_not_block_each_other(db: PgPool) {
    const PRODUCTS: usize = 20;
    let shop = Arc::new(shop(&db).await);
    for name in ["A", "B", "C", "D"] {
        shop.run::<AddCategory>(json!({"name": name}))
            .await
            .unwrap();
    }
    for (code, country) in [("eu", "FR"), ("us", "US")] {
        let market = json!({"code": code, "name": code, "currency": "EUR", "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    add_languages(&shop, &["en", "fr", "de"]).await;
    let line = |n: usize, round: usize| {
        json!({
            "key": format!("k-{n}"), "name": "Mug", "variants": [{"sku": format!("s-{n}")}],
            "categories": [["B"], ["A"]], "not_in_categories": [["C"]], "markets": {"eu": "yes"},
            "special": [{"language": "fr", "name": format!("Tasse {round}")}],
        })
    };
    let file: Vec<_> = (0..PRODUCTS).map(|n| line(n, 0)).collect();
    assert_eq!(shop.load("erp", &file).await.1, [20, 0, 0, 0]);
    let loads: Vec<_> = (0..5_u64)
        .map(|worker| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut state = worker + 1;
                for round in 0..15 {
                    let start = random(&mut state, PRODUCTS);
                    let file = (0..15).map(|n| line((start + n) % PRODUCTS, round));
                    let file: Vec<_> = file.collect();
                    let (results, totals) = shop.load("erp", &file).await;
                    assert_eq!(totals[3], 0, "{results:?}");
                }
            })
        })
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    // Each has products of its own for the places that no file names.
    let staff: Vec<_> = (0..5_usize)
        .map(|worker| {
            let (shop, stop) = (Arc::clone(&shop), Arc::clone(&stop));
            tokio::spawn(async move {
                let mut state = worker as u64 + 100;
                let mut last = HashMap::new();
                while !stop.load(Ordering::Relaxed) {
                    let product = worker + 1 + 5 * random(&mut state, PRODUCTS / 5);
                    let is_on = random(&mut state, 2) == 0;
                    let field = if is_on { "put" } else { "remove" };
                    // Also the places of the files, for several products in any order.
                    let mut all: Vec<_> = (1..=PRODUCTS).map(|id| id.to_string()).collect();
                    all.rotate_left(random(&mut state, PRODUCTS));
                    let category = (random(&mut state, 3) + 1).to_string();
                    let place = json!({"id": category, field: all[..6]});
                    shop.run::<PlaceProducts>(place).await.unwrap();
                    let offer = json!({"market": "1", "products": all[..6], "offered": "no"});
                    shop.run::<SetOffers>(offer).await.unwrap();

                    let place = json!({"id": "4", field: [product.to_string()]});
                    shop.run::<PlaceProducts>(place).await.unwrap();
                    let offered = if is_on { "yes" } else { "default" };
                    let offer = json!({"market": "2", "products": [product.to_string()], "offered": offered});
                    shop.run::<SetOffers>(offer).await.unwrap();
                    let address = format!("/products/{product}/special-values?language=de");
                    let old = shop.get(&address).await["items"][0]["version"].clone();
                    let name = if is_on { "Becher" } else { "" };
                    let values = json!({"id": product.to_string(), "language": "de", "version": old, "name": name});
                    shop.run::<SetSpecialValues>(values).await.unwrap();
                    last.insert(product as i64, is_on);
                }
                last
            })
        })
        .collect();
    for load in loads {
        load.await.unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    let state = async |sql: &'static str| -> Vec<i64> {
        sqlx::query_scalar(sql).fetch_all(&db).await.unwrap()
    };
    let mut wanted = Vec::new();
    for one in staff {
        let last = one.await.unwrap();
        wanted.extend(
            last.into_iter()
                .filter(|(_, is_on)| *is_on)
                .map(|(id, _)| id),
        );
    }
    wanted.sort_unstable();
    for sql in [
        "SELECT product_id FROM catalog.category_product WHERE category_id = 4 ORDER BY 1",
        "SELECT product_id FROM catalog.market_product WHERE market_id = 2 AND offered ORDER BY 1",
        "SELECT product_id FROM catalog.special_value WHERE language_id = 3 ORDER BY 1",
    ] {
        assert_eq!(state(sql).await, wanted, "{sql}");
    }
    // One more load brings everything of the file back.
    shop.load("erp", &file).await;
    let all: Vec<i64> = (1..=20).collect();
    for (sql, expected) in [
        (
            "SELECT product_id FROM catalog.category_product WHERE category_id = 1 ORDER BY 1",
            &all,
        ),
        (
            "SELECT product_id FROM catalog.category_product WHERE category_id = 2 ORDER BY 1",
            &all,
        ),
        (
            "SELECT product_id FROM catalog.category_product WHERE category_id = 3 ORDER BY 1",
            &vec![],
        ),
        (
            "SELECT product_id FROM catalog.market_product WHERE market_id = 1 AND offered ORDER BY 1",
            &all,
        ),
        (
            "SELECT product_id FROM catalog.special_value WHERE name = 'Tasse 0' ORDER BY 1",
            &all,
        ),
    ] {
        assert_eq!(state(sql).await, *expected, "{sql}");
    }
    assert_eq!(shop.load("erp", &file).await.1, [0, 0, 20, 0]);
    no_deadlocks(&db).await;
}
