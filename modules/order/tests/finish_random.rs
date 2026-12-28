//! SC-001: random orders, payments and stops. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, body, follow, pay, place, shop, visitor, with, work};
use tokio::task::JoinSet;

const GUESTS: u32 = 10;
const ORDERS_EACH: u32 = 100;

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// Orders again and again. Gives the state that each order must have in the end, and how often the shop has stopped.
async fn buyer(
    shop: Arc<Shop>,
    guest: u32,
    goods: Arc<Vec<String>>,
) -> (BTreeMap<i64, String>, u32) {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ u64::from(guest + 1));
    let guest = visitor(guest);
    let (mut expected, mut stops) = (BTreeMap::new(), 0);
    for _ in 0..ORDERS_EACH {
        let mut pieces = 0;
        for variant in goods
            .iter()
            .take(1 + usize::try_from(random.below(3)).unwrap())
        {
            let quantity = 1 + i64::try_from(random.below(3)).unwrap();
            shop.put_in(&guest, variant, quantity).await;
            pieces += quantity;
        }
        shop.to_paris(&guest).await;
        let has_code = random.below(2) == 0;
        if has_code {
            shop.choose(&guest, "codes", json!({"codes": ["WINTER"]}))
                .await;
        }
        let totals = shop.read(&guest).await;
        let total = totals["total"]["amount"].as_str().unwrap();
        let token = match random.below(20) {
            // The answer never comes, but the money is taken. Few, because each one waits for 20 seconds.
            0 => "timeout",
            1..=6 => "confirm",
            7..=12 => "approve",
            _ => "decline",
        };
        let payment = json!({"payment": {"provider": "test", "token": token}});
        let (status, answer) = place(&shop, &guest, with(body(total), payment)).await;
        assert_eq!(status, 200, "{answer}");
        let id = answer["id"].as_str().unwrap().parse().unwrap();
        expected.insert(
            id,
            match token {
                "decline" => "cancelled payment_declined 0 0".to_owned(),
                _ => format!("confirmed {pieces} {}", i32::from(has_code)),
            },
        );
        let number = answer["number"].as_str().unwrap();
        for _ in 0..random.below(3) {
            // The shop stops at any point, or the page is closed.
            let limit = Duration::from_millis(1 + random.below(40));
            let paying = tokio::time::timeout(limit, pay(&shop, &guest, number));
            stops += u32::from(paying.await.is_err());
        }
    }
    (expected, stops)
}

#[sqlx::test]
async fn every_order_has_the_result_of_its_payment(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut goods = Vec::new();
    for sku in ["SHIRT", "BOOK", "MUG"] {
        goods.push(shop.sold(sku, "10", json!({})).await);
    }
    let many = "UPDATE inventory.level SET quantity = 1000000";
    sqlx::raw_sql(many).execute(&db).await.unwrap();
    shop.promotion("Winter", "10", &["WINTER"], None).await;
    let goods = Arc::new(goods);
    let done = Arc::new(AtomicBool::new(false));
    let (own, end) = (Arc::clone(&shop), Arc::clone(&done));
    let worker = tokio::spawn(async move {
        while !end.load(Ordering::Relaxed) {
            follow(&own).await;
            work(&own).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    });
    let mut buyers = JoinSet::new();
    for guest in 0..GUESTS {
        buyers.spawn(buyer(Arc::clone(&shop), guest, Arc::clone(&goods)));
    }
    let (mut expected, mut stops) = (BTreeMap::new(), 0);
    for (own, stopped) in buyers.join_all().await {
        expected.extend(own);
        stops += stopped;
    }
    done.store(true, Ordering::Relaxed);
    worker.await.unwrap();
    // The worker goes on until nothing is left to do.
    for _ in 0..10 {
        work(&shop).await;
        follow(&shop).await;
    }
    println!("{} orders, {stops} stops", expected.len());
    assert_eq!(expected.len(), (GUESTS * ORDERS_EACH) as usize);
    assert!(stops > 100, "{stops}");

    let sql = "SELECT concat_ws(' ', id, state, cancel_reason,
             (SELECT coalesce(sum(quantity), 0) FROM inventory.reservation WHERE order_id = p.id),
             (SELECT count(*) FROM promotion.coupon_use WHERE order_id = p.id))
         FROM \"order\".purchase p ORDER BY p.id";
    let expected: Vec<_> = expected
        .iter()
        .map(|(id, state)| format!("{id} {state}"))
        .collect();
    assert_eq!(shop.texts(sql).await, expected);
    for (what, sql) in [
        (
            "a counter of the stock",
            "SELECT count(*) FROM inventory.level l WHERE reserved <> (
                 SELECT coalesce(sum(quantity), 0) FROM inventory.reservation r WHERE r.variant_id = l.variant_id)",
        ),
        (
            "the counter of the code",
            "SELECT count(*) FROM promotion.coupon WHERE used <> (SELECT count(*) FROM promotion.coupon_use)",
        ),
        (
            "not finished once",
            "SELECT count(*) FROM (SELECT FROM kernel.change WHERE kind = 'order.order'
                 GROUP BY record_id HAVING count(*) <> 2) t",
        ),
        (
            "another result than the payment",
            "SELECT count(*) FROM \"order\".purchase p JOIN payment.payment y ON y.id = p.payment_id
             WHERE (p.state, y.state) NOT IN (('confirmed', 'approved'), ('cancelled', 'declined'))",
        ),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }
}
