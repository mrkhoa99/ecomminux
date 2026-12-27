//! SC-001 of the spec `038-stock-reservation`: many orders at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Dice, Shop, no_deadlocks, problems, selling_shop};

#[sqlx::test]
async fn fifty_of_200_orders_get_a_piece(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    let (_, ids) = shop.product(&["S"]).await;
    // In two locations.
    shop.count("1", &[(&ids[0], 30, 0)]).await;
    shop.count("2", &[(&ids[0], 20, 0)]).await;
    let orders: Vec<_> = (0..200)
        .map(|order| {
            let (shop, id) = (Arc::clone(&shop), ids[0].clone());
            tokio::spawn(async move { shop.reserve(order, 1, &[(&id, 1)]).await })
        })
        .collect();
    let mut reserved = 0;
    for order in orders {
        match order.await.unwrap() {
            Ok(()) => reserved += 1,
            refused => assert_eq!(problems(refused), ["lines[0].quantity not_enough"]),
        }
    }
    assert_eq!(reserved, 50);
    assert_eq!(shop.reservations().await.len(), 50);
    shop.check_reservations().await;
    no_deadlocks(&shop).await;
}

/// The same order comes from ten callers, and is then released by ten.
#[sqlx::test]
async fn the_same_order_at_the_same_time_counts_once(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    let (_, ids) = shop.product(&["S", "M"]).await;
    shop.count("1", &[(&ids[0], 100, 0), (&ids[1], 100, 0)])
        .await;
    for order in 0..20 {
        for release in [false, true] {
            let callers: Vec<_> = (0..10)
                .map(|_| {
                    let (shop, ids) = (Arc::clone(&shop), ids.clone());
                    tokio::spawn(async move {
                        if release {
                            return shop.release(order).await;
                        }
                        shop.reserve(order, 1, &[(&ids[0], 2), (&ids[1], 1)]).await
                    })
                })
                .collect();
            for caller in callers {
                caller.await.unwrap().unwrap();
            }
            let expected = if release { 0 } else { 2 };
            assert_eq!(shop.reservations().await.len(), expected);
            shop.check_reservations().await;
        }
    }
}

/// Two commands never wait for each other, because each locks its levels in the same order.
#[sqlx::test]
async fn levels_are_locked_in_the_order_of_the_variants(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    let (_, ids) = shop.product(&["S", "M"]).await;
    let numbers: Vec<i64> = ids.iter().map(|id| id.parse().unwrap()).collect();
    // Saved in the other order, so that the order in the table does not help.
    for id in [&ids[1], &ids[0]] {
        shop.count("1", &[(id, 100, 0)]).await;
    }
    for step in ["reserve", "ship", "release"] {
        let mut other = db.begin().await.unwrap();
        let take = "SELECT FROM inventory.level WHERE variant_id = $1 FOR UPDATE";
        let first = sqlx::query(take).bind(numbers[0]);
        first.execute(&mut *other).await.unwrap();
        let caller = {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            tokio::spawn(async move {
                // The last variant is named first.
                let lines = |quantity| [(ids[1].as_str(), quantity), (ids[0].as_str(), quantity)];
                match step {
                    "reserve" => shop.reserve(1, 1, &lines(2)).await,
                    "ship" => shop.ship(1, 1, &lines(1)).await,
                    _ => shop.release(1).await,
                }
            })
        };
        let waiting = "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'";
        let wait = async {
            while shop.number(waiting).await == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), wait)
            .await
            .unwrap();
        // It waits for the first one, so it does not have the second one yet.
        let short = sqlx::raw_sql("SET LOCAL lock_timeout = '300ms'");
        short.execute(&mut *other).await.unwrap();
        let second = sqlx::query(take).bind(numbers[1]);
        let second = second.execute(&mut *other).await;
        assert!(second.is_ok(), "{step}: {second:?}");
        other.rollback().await.unwrap();
        caller.await.unwrap().unwrap();
    }
    assert_eq!(shop.reservations().await.len(), 0);
}

/// Ten staff members have read the same version, and one of them is first.
#[sqlx::test]
async fn one_of_ten_callers_sets_the_locations_of_a_market(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    sqlx::raw_sql("DELETE FROM inventory.market")
        .execute(&db)
        .await
        .unwrap();
    // In the first round, nobody has set them yet.
    for version in 0..10 {
        let callers: Vec<_> = (0..10)
            .map(|_| {
                let shop = Arc::clone(&shop);
                tokio::spawn(async move {
                    // Always others than before.
                    let locations = if version % 2 == 0 {
                        ["1", "2"]
                    } else {
                        ["2", "1"]
                    };
                    let mut body = json!({"locations": locations});
                    if version > 0 {
                        body["version"] = json!(version.to_string());
                    }
                    shop.send("PUT", "/markets/1/locations", &body).await.0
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
        assert_eq!(answers, expected, "{version}");
    }
}

type Held = BTreeMap<(i64, usize, i64), i64>;

/// What one caller does with its own orders. Gives what they hold in the end, by order, variant and location.
async fn some_orders(shop: &Shop, ids: &[String], caller: u64, counts: bool) -> Held {
    let mut dice = Dice(0x2545_f491_4f6c_dd1d ^ (caller * 7919));
    let mut held = Held::new();
    let own = |number: usize| i64::try_from(caller * 100).unwrap() + i64::try_from(number).unwrap();
    for number in 0..40 {
        let (start, step) = (dice.roll(5), [1, 4][dice.roll(2)]);
        let some: Vec<_> = (0..=dice.roll(3)).map(|n| (start + n * step) % 5).collect();
        let quantity = 1 + i32::try_from(dice.roll(3)).unwrap();
        match dice.roll(8) {
            0..=3 => {
                let lines: Vec<_> = some.iter().map(|n| (ids[*n].as_str(), quantity)).collect();
                // Some orders fail because too little is left.
                if let Err(refused) = shop.reserve(own(number), 1, &lines).await {
                    let found = problems::<()>(Err(refused));
                    assert!(
                        found.iter().all(|one| one.ends_with("not_enough")),
                        "{found:?}"
                    );
                    continue;
                }
                let sql = format!(
                    "SELECT format('%s %s %s', variant_id, location_id, quantity)
                     FROM inventory.reservation WHERE order_id = {}",
                    own(number)
                );
                for row in shop.texts(&sql).await {
                    let row: Vec<_> = row.split(' ').collect();
                    let variant = ids.iter().position(|id| id == row[0]).unwrap();
                    let place = (own(number), variant, row[1].parse().unwrap());
                    held.insert(place, row[2].parse().unwrap());
                }
            }
            4 => {
                let order = own(dice.roll(number + 1));
                shop.release(order).await.unwrap();
                held.retain(|place, _| place.0 != order);
            }
            5 | 6 => {
                let place = held.keys().nth(dice.roll(held.len().max(1))).copied();
                let Some((order, variant, location)) = place else {
                    continue;
                };
                let left = held[&(order, variant, location)];
                let sent = 1 + i64::try_from(dice.roll(usize::try_from(left).unwrap())).unwrap();
                let parcel = [(ids[variant].as_str(), i32::try_from(sent).unwrap())];
                match shop.ship(order, location, &parcel).await {
                    Ok(()) if sent == left => {
                        held.remove(&(order, variant, location));
                    }
                    Ok(()) => {
                        held.insert((order, variant, location), left - sent);
                    }
                    // Somebody has counted less.
                    refused => {
                        assert!(counts);
                        assert_eq!(problems(refused), ["lines[0].quantity not_enough"]);
                    }
                }
            }
            _ => {
                let location = ["1", "2"][dice.roll(2)];
                let (reason, change) = match counts && dice.roll(2) == 0 {
                    true => ("lost", -i64::from(quantity)),
                    false => ("received", 1),
                };
                let changes: Vec<_> = some.iter().map(|n| (ids[*n].as_str(), change)).collect();
                let status = shop.correct(location, reason, &changes).await.0;
                assert!(status == 200 || (counts && status == 422), "{status}");
            }
        }
    }
    held
}

#[sqlx::test]
async fn random_orders_at_the_same_time(db: PgPool) {
    let shop = Arc::new(selling_shop(&db).await);
    // First staff only add pieces, and then they also take away some that are reserved.
    for (round, counts) in [(0, false), (1, true)] {
        let skus: Vec<_> = (0..5).map(|n| format!("V{round}{n}")).collect();
        let skus: Vec<_> = skus.iter().map(String::as_str).collect();
        let (_, ids) = shop.product(&skus).await;
        for location in ["1", "2"] {
            let levels: Vec<_> = ids.iter().map(|id| (id.as_str(), 20, 0)).collect();
            shop.count(location, &levels).await;
        }
        let rule = match counts {
            // Nobody can hold more than there is, at any moment.
            false => {
                "ALTER TABLE inventory.level ADD CONSTRAINT never CHECK (reserved <= quantity)"
            }
            true => "ALTER TABLE inventory.level DROP CONSTRAINT never",
        };
        sqlx::raw_sql(rule).execute(&db).await.unwrap();
        let callers: Vec<_> = (0..10)
            .map(|caller| {
                let (shop, ids) = (Arc::clone(&shop), ids.clone());
                tokio::spawn(async move {
                    some_orders(&shop, &ids, round * 10 + caller + 1, counts).await
                })
            })
            .collect();
        let mut expected = Vec::new();
        for caller in callers {
            for ((order, variant, location), quantity) in caller.await.unwrap() {
                expected.push(format!("{order}: {} {location} {quantity}", ids[variant]));
            }
        }
        let own = ids.iter().map(|id| format!(": {id} ")).collect::<Vec<_>>();
        let mut found = shop.reservations().await;
        found.retain(|one| own.iter().any(|variant| one.contains(variant)));
        found.sort_unstable();
        expected.sort_unstable();
        assert!(expected.len() > 5, "{expected:?}");
        assert_eq!(found, expected);
        shop.check_reservations().await;
        shop.check_history().await;
    }
    no_deadlocks(&shop).await;
}
