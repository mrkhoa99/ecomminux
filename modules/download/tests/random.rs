//! SC-001: random orders whose buyers download, while staff renew and cancel them. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Bought, Ready, ready, visitor};
use tokio::task::JoinSet;

const ORDERS: u32 = 100;
const PEOPLE: u64 = 6;
const EACH: u32 = 400;

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % limit).unwrap()
    }
}

/// Counts what was started, refused, renewed and cancelled.
async fn person(
    ready: Arc<Ready>,
    orders: Arc<Vec<(String, Bought)>>,
    files: Arc<Vec<String>>,
    seed: u64,
) -> [u32; 4] {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ seed);
    let mut done = [0; 4];
    for _ in 0..EACH {
        // Often the same few, so that people meet.
        let most = if random.below(2) == 0 {
            10
        } else {
            u64::from(ORDERS)
        };
        let (guest, order) = &orders[random.below(most)];
        match random.below(40) {
            0..=1 => {
                let address = format!("orders/{}/renewal", order.id);
                let (status, answer) = ready.staff("POST", &address, json!({})).await;
                assert!(matches!(status, 200 | 409), "{answer}");
                done[2] += u32::from(status == 200);
            }
            2 => {
                let who = Some(("Authorization", &*ready.staff));
                let address = format!("admin/sales/orders/{}/cancel", order.id);
                let reason = json!({"reason": "other"});
                let shop = &ready.shop;
                let (status, answer) = shop.request(who, "POST", &address, None, &reason).await;
                assert!(matches!(status, 200 | 409), "{answer}");
                done[3] += u32::from(status == 200);
            }
            3..=12 => {
                // The day of the open downloads is over.
                let sql = format!(
                    "UPDATE download.start SET open_until = clock_timestamp()
                     WHERE order_id = {} AND open_until > clock_timestamp()",
                    order.id
                );
                ready.sql(&sql).await;
            }
            _ => {
                let file = &files[random.below(files.len() as u64)];
                let (status, answer) = ready.start(guest, order, file).await;
                assert!(matches!(status, 200 | 404 | 409), "{answer}");
                done[0] += u32::from(status == 200);
                done[1] += u32::from(status == 409);
            }
        }
    }
    done
}

#[sqlx::test]
async fn nobody_downloads_more_than_allowed(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let (one, mut files) = ready
        .book("ONE", &["a", "b"], json!({"downloads": 1}))
        .await;
    let (three, more) = ready.book("THREE", &["c"], json!({"downloads": 3})).await;
    files.extend(more);
    let mut orders = Vec::new();
    for number in 0..ORDERS {
        let guest = visitor(number + 1);
        let goods = [(&*one, 1 + i64::from(number % 2)), (&*three, 1)];
        let provider = ["test", "test_hold"][usize::from(number % 3 == 0)];
        let order = ready
            .buy(&guest, &goods[..1 + usize::from(number % 5 > 0)], provider)
            .await;
        orders.push((guest, order));
    }
    let (ready, orders, files) = (Arc::new(ready), Arc::new(orders), Arc::new(files));
    let mut people = JoinSet::new();
    for seed in 1..=PEOPLE {
        let (ready, orders, files) = (Arc::clone(&ready), Arc::clone(&orders), Arc::clone(&files));
        people.spawn(person(ready, orders, files, seed * 977));
    }
    let mut done = [0; 4];
    for own in people.join_all().await {
        for (sum, one) in done.iter_mut().zip(own) {
            *sum += one;
        }
    }
    println!("started, refused, renewed and cancelled: {done:?}");
    assert!(done.iter().all(|one| *one > 10), "{done:?}");
    for (what, sql) in [
        (
            "more downloads than allowed",
            "SELECT count(*) FROM (
                 SELECT s.order_id, s.file_id, count(*) AS used FROM download.start s LEFT JOIN download.renewal r USING (order_id)
                 WHERE r.renewed_at IS NULL OR s.started_at > r.renewed_at GROUP BY 1, 2
             ) u JOIN download.file f USING (file_id) JOIN download.limits l USING (variant_id)
             JOIN sales.line n ON n.purchase_id = u.order_id AND n.variant_id = f.variant_id
             WHERE u.used > l.downloads * n.quantity",
        ),
        (
            "a file of another product",
            "SELECT count(*) FROM download.start s JOIN download.file f USING (file_id) WHERE NOT EXISTS (
                 SELECT FROM sales.line n WHERE n.purchase_id = s.order_id AND n.variant_id = f.variant_id)",
        ),
        (
            "counted while one was open",
            "SELECT count(*) FROM download.start a JOIN download.start b
                 ON b.order_id = a.order_id AND b.file_id = a.file_id AND b.id > a.id
             WHERE b.started_at < a.open_until",
        ),
        (
            "started after the order was cancelled",
            "SELECT count(*) FROM download.start s JOIN sales.purchase o ON o.id = s.order_id
             WHERE o.state = 'cancelled' AND s.started_at > o.finished_at",
        ),
        (
            "started without money",
            "SELECT count(*) FROM download.start s JOIN sales.purchase o ON o.id = s.order_id
             JOIN payment.payment y ON y.id = o.payment_id WHERE y.holds_first AND NOT EXISTS (
                 SELECT FROM payment.move m WHERE m.payment_id = y.id AND m.kind = 'capture' AND m.state = 'done')",
        ),
        (
            "not in the change log",
            "SELECT abs((SELECT count(*) FROM download.start)
                 - (SELECT count(*) FROM kernel.change WHERE kind = 'download.start'))",
        ),
    ] {
        assert_eq!(ready.shop.number(sql).await, 0, "{what}");
    }
    // Nobody reads a file of a cancelled order.
    let mut read = 0;
    for (guest, order) in orders.iter() {
        let (status, list) = ready.list(guest, order).await;
        assert_eq!(status, 200, "{list}");
        for file in files.iter() {
            let address = ready.address(file).await;
            let found = ready.read(("Visitor", guest), &address, None).await.0;
            let known = list["files"].as_array().unwrap().iter();
            let mut open = known.filter(|one| one["open_until"] != Value::Null);
            let is_open = open.any(|one| one["file"] == json!(file));
            assert_eq!(found, if is_open { 200 } else { 404 }, "{list}");
            read += u32::from(is_open);
        }
    }
    assert!(read > 10, "{read}");
}
