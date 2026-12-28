//! SC-004: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use pricing::api::current_prices;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, euro, in_hours, shop, yen};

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

/// The price and version of each variant in the market 1.
async fn read(shop: &Shop, product: &str) -> HashMap<String, (i64, Value)> {
    let (_, answer) = shop.get(&format!("/products/{product}/base-prices")).await;
    let variants = answer["variants"].as_array().unwrap().iter();
    let price = |variant: &Value| {
        let price = &variant["prices"][0];
        let amount = price["price"]["amount"].as_str().unwrap();
        let whole: i64 = amount.strip_suffix(".00").unwrap().parse().unwrap();
        let id = variant["id"].as_str().unwrap().to_owned();
        (id, (whole, price["version"].clone()))
    };
    variants.map(price).collect()
}

#[sqlx::test]
async fn no_accepted_price_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (product, ids) = shop.product(&["A", "B", "C", "D", "E"]).await;
    let zero: Vec<_> = ids
        .iter()
        .map(|id| json!({"variant": id, "price": euro("0")}))
        .collect();
    assert_eq!(shop.set("1", json!(zero)).await.0, 200);
    let callers: Vec<_> = (0..10_usize)
        .map(|caller| {
            let (shop, product, ids) = (Arc::clone(&shop), product.clone(), ids.clone());
            tokio::spawn(async move {
                // Each adds one to three prices at once, in its own order.
                let mut saved = 0;
                while saved < 20 {
                    let now = read(&shop, &product).await;
                    let next = (0..3).map(|n| {
                        let step = [1, 2, 3, 4][caller % 4];
                        let id = &ids[(caller + saved + n * step) % 5];
                        let (price, version) = &now[id];
                        json!({"variant": id, "price": euro(&(price + 1).to_string()), "version": version})
                    });
                    let next: Vec<_> = next.collect();
                    match shop.set("1", json!(next)).await {
                        (200, _) => saved += 1,
                        (status, answer) => assert_eq!(status, 409, "{answer}"),
                    }
                }
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    let sum: i64 = read(&shop, &product)
        .await
        .values()
        .map(|(price, _)| price)
        .sum();
    assert_eq!(sum, 10 * 20 * 3);
    no_deadlocks(&shop.db).await;
}

#[sqlx::test]
async fn one_of_ten_callers_sets_the_first_price(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus: Vec<_> = (0..40).map(|n| format!("V{n}")).collect();
    let skus: Vec<_> = skus.iter().map(String::as_str).collect();
    let (_, ids) = shop.product(&skus).await;
    for round in ids.chunks(4) {
        let callers: Vec<_> = (0..10_usize)
            .map(|caller| {
                let (shop, mut ids) = (Arc::clone(&shop), round.to_vec());
                tokio::spawn(async move {
                    ids.rotate_left(caller % 4);
                    let price = euro(&caller.to_string());
                    let prices = ids.iter().map(|id| json!({"variant": id, "price": price}));
                    shop.set("1", json!(prices.collect::<Vec<_>>())).await.0
                })
            })
            .collect();
        let mut answers = Vec::new();
        for caller in callers {
            answers.push(caller.await.unwrap());
        }
        answers.sort_unstable();
        let mut expected = vec![409; 10];
        expected[0] = 200;
        assert_eq!(answers, expected);
        let list = round.join(",");
        let sql = format!(
            "SELECT count(DISTINCT micros) FROM pricing.base_price WHERE variant_id IN ({list})"
        );
        assert_eq!(shop.number(&sql).await, 1);
    }
    no_deadlocks(&shop.db).await;
}

#[sqlx::test]
async fn files_and_staff_change_the_same_prices(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus: Vec<_> = (0..30).map(|n| format!("V{n}")).collect();
    let skus: Vec<_> = skus.iter().map(String::as_str).collect();
    let (_, ids) = shop.product(&skus).await;
    let work = (0..6_usize).map(|caller| {
        let (shop, ids) = (Arc::clone(&shop), ids.clone());
        tokio::spawn(async move {
            for round in 0..8 {
                let text = (caller * 100 + round).to_string();
                if caller % 2 == 0 {
                    // Each file has all prices, and each sets some that another one removes.
                    let line = |n: usize| {
                        let gone = (n + caller + round).is_multiple_of(3);
                        let euros = if gone { Value::Null } else { euro(&text) };
                        json!({"sku": format!("V{n}"), "prices": {"eu": euros, "jp": yen(&text)}})
                    };
                    let file: Vec<_> = (0..30).map(line).collect();
                    let (_, end) = shop.load(&file).await;
                    assert_eq!(end["refused"], 0);
                } else {
                    let prices = ids.iter().rev().take(20);
                    let prices = prices.map(|id| json!({"variant": id, "price": euro(&text)}));
                    let (status, _) = shop.set("1", json!(prices.collect::<Vec<_>>())).await;
                    assert!([200, 409].contains(&status), "{status}");
                }
            }
        })
    });
    for one in work.collect::<Vec<_>>() {
        one.await.unwrap();
    }
    // All yen come from files, and every line was saved as a whole.
    let sql = "SELECT count(*) FROM pricing.base_price WHERE market_id = 2";
    assert_eq!(shop.number(sql).await, 30);
    no_deadlocks(&shop.db).await;
}

/// Large requests, so that they surely run at the same time, and in opposite orders.
#[sqlx::test]
async fn new_prices_in_opposite_orders(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus: Vec<_> = (0..600).map(|n| format!("V{n}")).collect();
    let skus: Vec<_> = skus.iter().map(String::as_str).collect();
    let mut ids = Vec::new();
    // An option has at most 200 values.
    for skus in skus.chunks(200) {
        ids.extend(shop.product(skus).await.1);
    }
    for _ in 0..10 {
        let callers = (0..4).map(|caller| {
            let (shop, mut ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                if caller % 2 == 0 {
                    ids.reverse();
                }
                let prices = ids
                    .iter()
                    .map(|id| json!({"variant": id, "price": euro("1")}));
                shop.set("1", json!(prices.collect::<Vec<_>>())).await.0
            })
        });
        let mut answers = Vec::new();
        for caller in callers.collect::<Vec<_>>() {
            answers.push(caller.await.unwrap());
        }
        answers.sort_unstable();
        assert_eq!(answers, [200, 409, 409, 409]);
        let clear = sqlx::query("DELETE FROM pricing.base_price");
        clear.execute(&db).await.unwrap();
    }
    no_deadlocks(&shop.db).await;
}

/// Eight callers change prices of a list, and two its period. Meanwhile, shoppers always find a price.
#[sqlx::test]
async fn ten_callers_change_the_same_list(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (_, ids) = shop.product(&["A", "B", "C"]).await;
    let list = shop.list(Some(&in_hours(-1)), None).await;
    for id in &ids {
        shop.in_list(&list, id, 1, euro("0")).await;
    }
    let numbers: Vec<_> = ids.iter().map(|id| (id.parse().unwrap(), 1)).collect();
    let callers = (0..8_usize).map(|caller| {
        let (shop, ids) = (Arc::clone(&shop), ids.clone());
        tokio::spawn(async move {
            let mut saved = 0;
            while saved < 15 {
                let (_, now) = shop.get("/price-lists/1/prices").await;
                let next = (0..2).map(|n| {
                    let id = &ids[(caller + saved + n * (caller % 2 + 1)) % 3];
                    let items = now["items"].as_array().unwrap();
                    let old = items.iter().find(|one| one["variant"] == **id).unwrap();
                    let amount = old["price"]["amount"].as_str().unwrap();
                    let whole: i64 = amount.strip_suffix(".00").unwrap().parse().unwrap();
                    let price = euro(&(whole + 1).to_string());
                    json!({"variant": id, "price": price, "version": old["version"]})
                });
                let next = json!({"prices": next.collect::<Vec<_>>()});
                match shop.change("PUT", "/price-lists/1/prices", next).await {
                    (200, _) => saved += 1,
                    (status, answer) => assert_eq!(status, 409, "{answer}"),
                }
            }
        })
    });
    let editors = (0..2_i64).map(|caller| {
        let shop = Arc::clone(&shop);
        tokio::spawn(async move {
            let start = shop.start_of("1").await;
            let mut saved = 0;
            while saved < 15 {
                let end = in_hours(100 + saved * 2 + caller);
                match shop.plan("1", Some(&start), Some(&end)).await {
                    (200, _) => saved += 1,
                    (status, answer) => assert_eq!(status, 409, "{answer}"),
                }
            }
        })
    });
    let callers: Vec<_> = callers.chain(editors).collect();
    let mut reads = 0;
    while !callers.iter().all(tokio::task::JoinHandle::is_finished) {
        let prices = current_prices(&shop.database, 1, None, &numbers, None).await;
        assert!(prices.unwrap().iter().all(Option::is_some));
        reads += 1;
    }
    for caller in callers {
        caller.await.unwrap();
    }
    assert!(reads > 20, "{reads}");
    let sum = "SELECT (sum(micros) / 1000000)::bigint FROM pricing.list_price";
    assert_eq!(shop.number(sum).await, 8 * 15 * 2);
    let versions = "SELECT version FROM pricing.price_list";
    assert_eq!(shop.number(versions).await, 1 + 2 * 15);
    // Each price ended exactly when the next one began, and none is missing.
    let past = "SELECT count(*) FROM pricing.past_price";
    assert_eq!(shop.number(past).await, 8 * 15 * 2);
    let gaps = "SELECT count(*) FROM (
             SELECT counted_until, micros, lead(counted_from) OVER w AS next,
                 lead(micros) OVER w AS higher
             FROM pricing.past_price WINDOW w AS (PARTITION BY variant_id ORDER BY counted_from)
         ) p WHERE next <> counted_until OR higher <> micros + 1000000";
    assert_eq!(shop.number(gaps).await, 0);
    no_deadlocks(&shop.db).await;
}
