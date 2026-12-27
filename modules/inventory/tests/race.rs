//! SC-001: many callers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, mistakes, shop};

/// The callers never waited for each other in a circle. Their answers do not show it, because such a command runs again.
async fn no_deadlocks(shop: &Shop) {
    // Always the same connection, because it ends all others.
    let mut own = shop.db.acquire().await.unwrap();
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

/// 200 callers want one of 50 pieces.
#[sqlx::test]
async fn the_last_piece_is_taken_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (product, ids) = shop.product(&["S"]).await;
    shop.count("1", &[(&ids[0], 50, 0)]).await;
    let callers: Vec<_> = (0..200)
        .map(|_| {
            let (shop, id) = (Arc::clone(&shop), ids[0].clone());
            tokio::spawn(async move { shop.correct("1", "lost", &[(&id, -1)]).await })
        })
        .collect();
    let mut saved = 0;
    for caller in callers {
        match caller.await.unwrap() {
            (200, _) => saved += 1,
            (_, answer) => assert_eq!(mistakes(&answer), ["changes[0].change not_enough"]),
        }
    }
    assert_eq!(saved, 50);
    assert_eq!(shop.levels(&product).await, ["S 1 0"]);
    shop.check_history().await;
}

#[sqlx::test]
async fn one_of_ten_callers_enters_the_first_level(db: PgPool) {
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
                    let quantity = i64::try_from(caller).unwrap();
                    let levels: Vec<_> = ids.iter().map(|id| (id.as_str(), quantity, 0)).collect();
                    shop.count("1", &levels).await.0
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
    }
    shop.check_history().await;
    no_deadlocks(&shop).await;
}

/// Two commands never wait for each other, because each locks its levels in the same order.
#[sqlx::test]
async fn levels_are_locked_in_the_order_of_the_variants(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (product, ids) = shop.product(&["S", "M"]).await;
    let numbers: Vec<i64> = ids.iter().map(|id| id.parse().unwrap()).collect();
    let new = "INSERT INTO inventory.level VALUES ($1, 1, 0, 0)";
    let old = "SELECT FROM inventory.level WHERE variant_id = $1 FOR UPDATE";
    // First without levels, and then with them.
    for (round, take) in [(1, new), (2, old)] {
        let mut other = db.begin().await.unwrap();
        let first = sqlx::query(take).bind(numbers[0]);
        first.execute(&mut *other).await.unwrap();
        let caller = {
            let (shop, ids) = (Arc::clone(&shop), ids.clone());
            // The last variant is named first.
            let changes = async move {
                shop.correct("1", "received", &[(&ids[1], 1), (&ids[0], 1)])
                    .await
            };
            tokio::spawn(changes)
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
        assert!(second.is_ok(), "round {round}: {second:?}");
        other.rollback().await.unwrap();
        assert_eq!(caller.await.unwrap().0, 200);
        let expected = [format!("S 1 {round}"), format!("M 1 {round}")];
        assert_eq!(shop.levels(&product).await, expected);
    }
}

#[sqlx::test]
async fn no_accepted_name_of_a_location_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let callers: Vec<_> = (0..10)
        .map(|caller| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut saved = 0;
                while saved < 5 {
                    let (_, list) = shop.get("/locations").await;
                    let version = &list["items"][0]["version"];
                    let name = format!("{caller} {saved}");
                    let edit = json!({"version": version, "name": name});
                    match shop.send("PUT", "/locations/1", &edit).await.0 {
                        200 => saved += 1,
                        status => assert_eq!(status, 409),
                    }
                }
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    let (_, list) = shop.get("/locations").await;
    assert_eq!(list["items"][0]["version"], "51");
}

struct Dice(u64);

impl Dice {
    /// From 0 to `sides` - 1.
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }
}

/// Counts, corrections and files at once. Gives how many corrections of a caller were accepted, added up.
#[sqlx::test]
async fn random_changes_at_the_same_time(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus = ["A", "B", "C", "D", "E", "F"];
    let (product, ids) = shop.product(&skus).await;
    let callers: Vec<_> = (0..10_u64)
        .map(|caller| {
            let (shop, ids, product) = (Arc::clone(&shop), ids.clone(), product.clone());
            tokio::spawn(async move {
                let mut dice = Dice(0x1234_5678_9abc_def1 ^ (caller * 7919));
                let (mut moved, mut refused) = (0, 0);
                for _ in 0..40 {
                    // Up to four variants, in any order.
                    let start = dice.roll(6);
                    let step = [1, 5][dice.roll(2)];
                    let some = (0..=dice.roll(4)).map(|n| (start + n * step) % 6);
                    let some: Vec<_> = some.collect();
                    let location = ["1", "2"][dice.roll(2)];
                    let quantity = i64::try_from(dice.roll(9)).unwrap();
                    let (status, answer) = match dice.roll(6) {
                        0 => {
                            let line = |n: &usize| {
                                json!({"sku": skus[*n], "levels": {"paris": quantity, "lyon": 3}})
                            };
                            let lines: Vec<_> = some.iter().map(line).collect();
                            let (_, end) = shop.load(&lines).await;
                            assert_eq!(end["refused"], 0, "{end}");
                            continue;
                        }
                        1 => {
                            let (_, now) = shop.get(&format!("/products/{product}/levels")).await;
                            let version = |n: usize| -> i64 {
                                let levels = now["variants"][n]["levels"].as_array().unwrap();
                                let own = levels.iter().find(|one| one["location"] == location);
                                let own = own.map(|one| one["version"].as_str().unwrap());
                                own.map_or(0, |version| version.parse().unwrap())
                            };
                            let levels = some.iter().map(|n| (ids[*n].as_str(), quantity, version(*n)));
                            shop.count(location, &levels.collect::<Vec<_>>()).await
                        }
                        _ => {
                            let change = if dice.roll(2) == 0 { quantity + 1 } else { -quantity - 1 };
                            let changes = some.iter().map(|n| (ids[*n].as_str(), change));
                            let changes: Vec<_> = changes.collect();
                            let answer = shop.correct(location, "other", &changes).await;
                            if answer.0 == 200 {
                                moved += change * i64::try_from(changes.len()).unwrap();
                            }
                            answer
                        }
                    };
                    match status {
                        200 => {}
                        409 => refused += 1,
                        _ => {
                            let mistakes = mistakes(&answer);
                            assert!(mistakes.iter().all(|one| one.ends_with("not_enough")), "{answer}");
                            refused += 1;
                        }
                    }
                }
                (moved, refused)
            })
        })
        .collect();
    let (mut moved, mut refused) = (0, 0);
    for caller in callers {
        let (own_moved, own_refused) = caller.await.unwrap();
        moved += own_moved;
        refused += own_refused;
    }
    assert!(refused > 20, "{refused}");
    // No accepted correction is lost, and none was saved that was refused.
    let sum = "SELECT sum(change)::bigint FROM inventory.stock_change WHERE reason = 'other'";
    assert_eq!(shop.number(sum).await, moved);
    let lowest = "SELECT min(quantity) FROM inventory.stock_change";
    assert_eq!(shop.number(lowest).await, 0);
    // Each entry goes on from the one before it.
    let gaps = "SELECT count(*) FROM (SELECT quantity - change AS before, coalesce(lag(quantity)
             OVER (PARTITION BY variant_id, location_id ORDER BY id), 0) AS last
         FROM inventory.stock_change) h WHERE before <> last";
    assert_eq!(shop.number(gaps).await, 0);
    shop.check_history().await;
    no_deadlocks(&shop).await;
    let empty: &[Value] = &[];
    assert_ne!(
        shop.get(&format!("/variants/{}/changes", ids[0])).await.1["items"],
        json!(empty)
    );
}
