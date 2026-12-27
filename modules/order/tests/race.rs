//! SC-001: many buyers at the same time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, ORDERS, Shop, body, mistakes, place, saved, shop, visitor};
use tokio::task::JoinSet;

/// Sends the order again until there is a clear answer, as a client does. The key makes this safe.
async fn insist(shop: &Shop, guest: &str, total: &str) -> (u16, Value) {
    for _ in 0..20 {
        let who = Some(("Visitor", guest));
        let answer = shop
            .request(who, "POST", ORDERS, Some("one"), &body(total))
            .await;
        if answer.0 != 503 {
            return answer;
        }
    }
    panic!("the shop is too slow");
}

/// Each of them wants one piece.
async fn buyers(shop: &Arc<Shop>, variant: &str, number: u32, codes: Value) -> Vec<String> {
    let mut guests = Vec::new();
    for guest in 0..number {
        let guest = visitor(guest);
        shop.put_in(&guest, variant, 1).await;
        shop.to_paris(&guest).await;
        if codes != json!([]) {
            shop.choose(&guest, "codes", json!({"codes": codes})).await;
        }
        guests.push(guest);
    }
    guests
}

#[sqlx::test]
async fn fifty_pieces_for_two_hundred_buyers(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let guests = buyers(&shop, &shirt, 200, json!([])).await;
    let few = "UPDATE inventory.level SET quantity = 50";
    sqlx::raw_sql(few).execute(&db).await.unwrap();
    let mut orders = JoinSet::new();
    for guest in guests {
        let shop = Arc::clone(&shop);
        orders.spawn(async move { insist(&shop, &guest, "35.00").await });
    }
    let mut sold = 0;
    for (status, answer) in orders.join_all().await {
        if status == 200 {
            sold += 1;
            continue;
        }
        // Either the look or the reservation has found out.
        let mistakes = mistakes(&answer);
        assert!(
            ["cart lines", "lines[0].quantity not_enough"].contains(&&*mistakes[0]),
            "{answer}"
        );
    }
    assert_eq!(sold, 50);
    assert_eq!(saved(&shop).await, [50, 50, 50, 0, 50, 50]);
    let without = "SELECT count(*) FROM \"order\".purchase p
         WHERE NOT EXISTS (SELECT FROM inventory.reservation r WHERE r.order_id = p.id)";
    assert_eq!(shop.number(without).await, 0);
    assert_eq!(shop.number("SELECT count(*) FROM cart.line").await, 150);
}

#[sqlx::test]
async fn a_code_with_three_uses(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.promotion("Winter", "10", &["WINTER"], Some(3)).await;
    let guests = buyers(&shop, &shirt, 20, json!(["WINTER"])).await;
    let mut orders = JoinSet::new();
    for guest in guests {
        let shop = Arc::clone(&shop);
        orders.spawn(async move { insist(&shop, &guest, "32.00").await });
    }
    let answers = orders.join_all().await;
    let used = answers.iter().filter(|(status, _)| *status == 200).count();
    assert_eq!(used, 3, "{answers:?}");
    assert_eq!(saved(&shop).await, [3, 3, 3, 3, 3, 3]);
}

/// A buyer clicks twice, or has two windows.
#[sqlx::test]
async fn one_cart_is_ordered_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    for round in 1..=10 {
        shop.put_in(ANNA, &shirt, 1).await;
        shop.to_paris(ANNA).await;
        let key = format!("round-{round}");
        let mut windows = JoinSet::new();
        for window in 0..10 {
            let (shop, key) = (Arc::clone(&shop), key.clone());
            windows.spawn(async move {
                // Half of them are copies of one request.
                if window % 2 == 0 {
                    let who = Some(("Visitor", ANNA));
                    shop.request(who, "POST", ORDERS, Some(&key), &body("35.00"))
                        .await
                } else {
                    place(&shop, ANNA, body("35.00")).await
                }
            });
        }
        let answers = windows.join_all().await;
        let mut ids: Vec<_> = answers
            .iter()
            .filter(|(status, _)| *status == 200)
            .collect();
        assert!(!ids.is_empty(), "{answers:?}");
        ids.dedup();
        assert_eq!(ids.len(), 1, "{answers:?}");
        assert!(
            answers
                .iter()
                .all(|(status, _)| [200, 409, 422].contains(status)),
            "{answers:?}"
        );
        assert_eq!(saved(&shop).await[0], round);
    }
}
