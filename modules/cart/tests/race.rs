//! SC-001: many callers on one cart. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, mistakes, shop};

/// The cart is new in each round, so the callers also add it at the same moment.
#[sqlx::test]
async fn every_piece_counts(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (_, ids) = shop.product(&["S", "M"]).await;
    for round in 0..10 {
        let guest = format!("{round:064}");
        let tabs: Vec<_> = (0..20)
            .map(|tab| {
                let (shop, guest, id) = (Arc::clone(&shop), guest.clone(), ids[tab % 2].clone());
                tokio::spawn(async move { shop.put_in(&guest, &id, 3).await.0 })
            })
            .collect();
        for tab in tabs {
            assert_eq!(tab.await.unwrap(), 200);
        }
        let mut lines = shop.short(&guest).await;
        lines.sort_unstable();
        let mut expected = [&ids[0], &ids[1]].map(|id| format!("{id} x 30 no_price"));
        expected.sort_unstable();
        assert_eq!(lines, expected);
    }
    assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, 10);
}

/// 20 callers want the last line that fits.
#[sqlx::test]
async fn a_cart_never_has_101_lines(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus: Vec<_> = (0..119).map(|n| format!("V{n}")).collect();
    let mut ids = Vec::new();
    for part in skus.chunks(40) {
        let part: Vec<_> = part.iter().map(String::as_str).collect();
        ids.extend(shop.product(&part).await.1);
    }
    let last = ids.split_off(99);
    for id in &ids {
        shop.put_in(ANNA, id, 1).await;
    }
    let tabs: Vec<_> = last
        .into_iter()
        .map(|id| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move { shop.put_in(ANNA, &id, 1).await })
        })
        .collect();
    let mut saved = 0;
    for tab in tabs {
        match tab.await.unwrap() {
            (200, _) => saved += 1,
            (_, answer) => assert_eq!(mistakes(&answer), ["lines too_many"]),
        }
    }
    assert_eq!((saved, shop.lines(ANNA).await.len()), (1, 100));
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

/// Each caller has two variants of its own in the same cart, and knows what must be there.
#[sqlx::test]
async fn random_changes_of_one_cart(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let skus: Vec<_> = (0..20).map(|n| format!("V{n}")).collect();
    let skus: Vec<_> = skus.iter().map(String::as_str).collect();
    let (_, ids) = shop.product(&skus).await;
    let tabs: Vec<_> = (0..10_usize)
        .map(|tab| {
            let (shop, own) = (Arc::clone(&shop), ids[tab * 2..tab * 2 + 2].to_vec());
            tokio::spawn(async move {
                let mut dice = Dice(0x5851_f42d_4c95_7f2d ^ (tab as u64 * 7919));
                let mut known = [0_i64; 2];
                for _ in 0..60 {
                    let which = dice.roll(2);
                    let pieces = 1 + i64::try_from(dice.roll(9)).unwrap();
                    let line = format!("eu_web/lines/{}", own[which]);
                    let (status, expected) = match dice.roll(4) {
                        0 => {
                            known[which] = 0;
                            (shop.send(ANNA, "DELETE", &line, Value::Null).await.0, 200)
                        }
                        1 => {
                            let is_there = known[which] > 0;
                            known[which] = if is_there { pieces } else { 0 };
                            let set = shop.send(ANNA, "PUT", &line, json!({"quantity": pieces}));
                            (set.await.0, if is_there { 200 } else { 404 })
                        }
                        _ => {
                            known[which] += pieces;
                            (shop.put_in(ANNA, &own[which], pieces).await.0, 200)
                        }
                    };
                    assert_eq!(status, expected);
                }
                own.into_iter().zip(known).collect::<Vec<_>>()
            })
        })
        .collect();
    let mut expected = Vec::new();
    for tab in tabs {
        let left = tab
            .await
            .unwrap()
            .into_iter()
            .filter(|(_, pieces)| *pieces > 0);
        expected.extend(left.map(|(id, pieces)| format!("{id} x {pieces} no_price")));
    }
    let mut lines = shop.short(ANNA).await;
    lines.sort_unstable();
    expected.sort_unstable();
    assert_eq!(lines, expected);
}

/// New carts that come together delete old ones, and never wait for each other or for a buyer who comes back.
#[sqlx::test]
async fn old_carts_go_while_buyers_come_back(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (_, ids) = shop.product(&["S"]).await;
    for old in 0..100 {
        shop.put_in(&format!("{old:064}"), &ids[0], 1).await;
    }
    let older = "UPDATE cart.cart SET changed_at = now() - interval '91 days'";
    sqlx::raw_sql(older).execute(&db).await.unwrap();
    let callers: Vec<_> = (0..40)
        .map(|caller| {
            let (shop, id) = (Arc::clone(&shop), ids[0].clone());
            // Half of them are new, and half come back.
            let guest = if caller % 2 == 0 {
                1000 + caller
            } else {
                caller
            };
            tokio::spawn(async move {
                let guest = format!("{guest:064}");
                let (status, answer) = shop.put_in(&guest, &id, 1).await;
                assert_eq!(status, 200, "{answer}");
                // One who came too late has a new cart.
                let pieces = answer["pieces"].as_i64().unwrap();
                assert_eq!(
                    shop.short(&guest).await,
                    [format!("{id} x {pieces} no_price")]
                );
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, 40);
}
