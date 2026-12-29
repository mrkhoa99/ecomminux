//! SC-001: random orders that several people send, take back and cancel. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::sync::Arc;

use ecomminux_kernel::Module;
use fulfilment::Fulfilment;
use payment::api::SetMethods;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, body, follow, key, place, shop_with, visitor, with, work};
use tokio::task::JoinSet;

const ORDERS: u64 = 500;
const PEOPLE: u64 = 5;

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

async fn person(shop: Arc<Shop>, staff: String, seed: u64, goods: Vec<String>) -> [u32; 3] {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ seed);
    let mut done = [0; 3];
    for _ in 0..600 {
        let order = 1 + random.below(ORDERS);
        let (what, address, body) = match random.below(6) {
            0..=2 => {
                let variant = &goods[usize::try_from(random.below(3)).unwrap()];
                let quantity = 1 + random.below(2);
                let body = match random.below(3) {
                    0 => json!({"location": "1"}),
                    _ => {
                        json!({"location": "1", "lines": [{"variant": variant, "quantity": quantity}]})
                    }
                };
                (0, format!("admin/fulfilment/orders/{order}/parcels"), body)
            }
            3 | 4 => {
                let parcel = 1 + random.below(300);
                let body = json!({"restock": true});
                (1, format!("admin/fulfilment/parcels/{parcel}/return"), body)
            }
            _ => {
                let body = json!({"reason": "other"});
                (2, format!("admin/sales/orders/{order}/cancel"), body)
            }
        };
        let who = Some(("Authorization", &*staff));
        let (status, answer) = shop.request(who, "POST", &address, None, &body).await;
        assert!(matches!(status, 200 | 404 | 409 | 422), "{status} {answer}");
        done[what] += u32::from(status == 200);
    }
    done
}

#[sqlx::test]
async fn every_piece_is_somewhere_once(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Fulfilment)];
    let shop = Arc::new(shop_with(&db, more, true).await);
    let methods =
        ["test_hold", "cash_on_delivery"].map(|one| json!({"provider": one, "name": one}));
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let mut goods = Vec::new();
    for sku in ["SHIRT", "BOOK", "MUG"] {
        goods.push(shop.sold(sku, "10", json!({})).await);
    }
    sqlx::raw_sql("UPDATE inventory.level SET quantity = 100000")
        .execute(&db)
        .await
        .unwrap();
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for order in 0..ORDERS {
        let guest = visitor(u32::try_from(order).unwrap());
        for variant in goods
            .iter()
            .take(1 + usize::try_from(random.below(3)).unwrap())
        {
            let quantity = 1 + i64::try_from(random.below(3)).unwrap();
            shop.put_in(&guest, variant, quantity).await;
        }
        shop.to_paris(&guest).await;
        let totals = shop.read(&guest).await;
        let provider = ["test_hold", "cash_on_delivery"][usize::from(order % 2 == 0)];
        let payment = json!({"payment": {"provider": provider, "token": "approve"}});
        let body = with(body(totals["total"]["amount"].as_str().unwrap()), payment);
        assert_eq!(place(&shop, &guest, body).await.0, 200);
    }
    work(&shop).await;
    follow(&shop).await;
    work(&shop).await;
    let staff = key(
        &shop,
        &["fulfilment.send", "sales.cancel", "fulfilment.view"],
    )
    .await;
    let mut people = JoinSet::new();
    for seed in 1..=PEOPLE {
        people.spawn(person(
            Arc::clone(&shop),
            staff.clone(),
            seed * 977,
            goods.clone(),
        ));
    }
    let mut done = [0; 3];
    for own in people.join_all().await {
        for (sum, one) in done.iter_mut().zip(own) {
            *sum += one;
        }
    }
    println!("sent, returned and cancelled: {done:?}");
    assert!(done.iter().all(|one| *one > 50), "{done:?}");
    for _ in 0..3 {
        work(&shop).await;
        follow(&shop).await;
    }
    for (what, sql) in [
        (
            "a level",
            "SELECT count(*) FROM inventory.level l WHERE quantity <> 100000 - (
                 SELECT coalesce(sum(n.quantity), 0) FROM fulfilment.parcel_line n JOIN fulfilment.parcel p ON p.id = n.parcel_id
                 WHERE n.variant_id = l.variant_id AND p.state = 'sent')",
        ),
        (
            "a counter of the reservations",
            "SELECT count(*) FROM inventory.level l WHERE reserved <> (
                 SELECT coalesce(sum(quantity), 0) FROM inventory.reservation r WHERE r.variant_id = l.variant_id)",
        ),
        (
            "pieces of a confirmed order",
            "SELECT count(*) FROM sales.line n JOIN sales.purchase o ON o.id = n.purchase_id
             WHERE o.state = 'confirmed' AND n.quantity <> (
                 SELECT coalesce(sum(quantity), 0) FROM inventory.reservation WHERE order_id = o.id AND variant_id = n.variant_id
             ) + (
                 SELECT coalesce(sum(m.quantity), 0) FROM fulfilment.parcel_line m JOIN fulfilment.parcel p ON p.id = m.parcel_id
                 WHERE p.order_id = o.id AND m.variant_id = n.variant_id)",
        ),
        (
            "a cancelled order with a parcel that is away",
            "SELECT count(*) FROM sales.purchase o JOIN fulfilment.parcel p ON p.order_id = o.id
             WHERE o.state = 'cancelled' AND p.state = 'sent'",
        ),
        (
            "goods that left without money",
            "SELECT count(*) FROM fulfilment.parcel p JOIN sales.purchase o ON o.id = p.order_id
             JOIN payment.payment y ON y.id = o.payment_id
             WHERE y.holds_first AND NOT EXISTS (
                 SELECT FROM payment.move m WHERE m.payment_id = y.id AND m.kind = 'capture' AND m.state = 'done')",
        ),
        (
            "money that is owed",
            "SELECT count(*) FROM payment.payment WHERE owes",
        ),
        (
            "the list of open orders",
            "SELECT count(*) FROM (
                 SELECT DISTINCT r.order_id FROM inventory.reservation r JOIN sales.purchase o ON o.id = r.order_id
                 WHERE o.state = 'confirmed'
             ) a FULL JOIN fulfilment.open_order b USING (order_id) WHERE a.order_id IS NULL OR b.order_id IS NULL",
        ),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }
}
