//! SC-002: random orders while everything changes. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use sales::api::calculate_again;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{Shop, body, mistakes, place, shop, visitor};
use tokio::task::JoinSet;

const ORDERS: u32 = 1000;

const CODES: [&[&str]; 3] = [&[], &["WINTER"], &["WINTER", "SPRING"]];

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
    fn one<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[usize::try_from(self.below(list.len() as u64)).unwrap()]
    }
}

/// Orders again and again, with the total that it has just seen. Gives the total for each order, and counts why others were refused.
async fn buyer(
    shop: Arc<Shop>,
    guest: u32,
    goods: Arc<Vec<String>>,
    placed: Arc<AtomicU32>,
) -> (BTreeMap<String, String>, BTreeMap<String, u32>) {
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ u64::from(guest + 1));
    let guest = visitor(guest);
    let (mut orders, mut refused) = (BTreeMap::new(), BTreeMap::new());
    while placed.load(Ordering::Relaxed) < ORDERS {
        for _ in 0..=random.below(3) {
            shop.put_in(
                &guest,
                random.one::<String>(&goods),
                1 + i64::try_from(random.below(3)).unwrap(),
            )
            .await;
        }
        shop.put(&guest, "address", json!({"country": "FR"})).await;
        let method = random.one(&["standard", "express"]);
        shop.put(&guest, "shipping_method", json!({"method": method}))
            .await;
        let codes = random.one(&CODES);
        shop.put(&guest, "codes", json!({"codes": codes})).await;
        let totals = shop.read(&guest).await;
        let total = totals["total"]["amount"].as_str();
        let is_ready = totals["missing"] == json!([]);
        let Some(total) = total.filter(|_| is_ready) else {
            // Something is sold out.
            *refused.entry("sold out".to_owned()).or_default() += 1;
            shop.send(&guest, "DELETE", "cart/channels/eu_web/lines", Value::Null)
                .await;
            continue;
        };
        // Another window of the same buyer.
        let other = async {
            if random.below(3) == 0 {
                shop.put_in(&guest, &goods[0], 1).await;
            }
        };
        let order = body(total);
        let ((status, answer), ()) = tokio::join!(place(&shop, &guest, order), other);
        let reason = match status {
            200 => {
                placed.fetch_add(1, Ordering::Relaxed);
                let id = answer["id"].as_str().unwrap().to_owned();
                assert_eq!(orders.insert(id, total.to_owned()), None);
                continue;
            }
            422 => mistakes(&answer)[0].clone(),
            409 | 503 => status.to_string(),
            _ => panic!("{answer}"),
        };
        *refused.entry(reason).or_default() += 1;
    }
    (orders, refused)
}

#[sqlx::test]
async fn every_order_adds_up_and_costs_what_was_shown(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut goods = Vec::new();
    for (place, price) in ["19.99", "5.01", "0.35", "120"].into_iter().enumerate() {
        goods.push(shop.sold(&format!("GOODS-{place}"), price, json!({})).await);
    }
    goods.push(
        shop.sold("CARD", "7.77", json!({"delivery": "gift_card"}))
            .await,
    );
    shop.promotion("Winter", "15", &["WINTER"], Some(200)).await;
    shop.promotion("Spring", "3", &["SPRING"], None).await;
    let goods = Arc::new(goods);
    let placed = Arc::new(AtomicU32::new(0));
    let done = Arc::new(AtomicBool::new(false));

    // Staff change prices all the time, and stock comes in. On a slow computer, prices must wait for the orders: if they always
    // change between the total and the order, no order is ever right.
    let (own, ids, end) = (Arc::clone(&shop), Arc::clone(&goods), Arc::clone(&done));
    let count = Arc::clone(&placed);
    let staff = tokio::spawn(async move {
        let (mut random, mut changes) = (Random(7), 0);
        while !end.load(Ordering::Relaxed) {
            let (variant, micros) = (
                random.one::<String>(&ids),
                10_000 * (1 + random.below(9000)),
            );
            let is_new_price = changes < 50 + 2 * count.load(Ordering::Relaxed);
            changes += u32::from(is_new_price);
            let sql = format!(
                "UPDATE pricing.base_price SET micros = {micros} WHERE variant_id = {variant} AND {is_new_price};
                 UPDATE inventory.level SET quantity = quantity + 3 WHERE variant_id = {variant};"
            );
            sqlx::raw_sql(AssertSqlSafe(sql))
                .execute(&own.db)
                .await
                .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(random.below(40))).await;
        }
    });
    let mut buyers = JoinSet::new();
    for guest in 0..8 {
        buyers.spawn(buyer(
            Arc::clone(&shop),
            guest,
            Arc::clone(&goods),
            Arc::clone(&placed),
        ));
    }
    let (mut orders, mut refused) = (BTreeMap::new(), BTreeMap::<_, u32>::new());
    for (own, reasons) in buyers.join_all().await {
        orders.extend(own);
        for (reason, times) in reasons {
            *refused.entry(reason).or_default() += times;
        }
    }
    done.store(true, Ordering::Relaxed);
    staff.await.unwrap();
    println!("{} orders, refused: {refused:?}", orders.len());

    // Each order costs what its buyer has seen, and there are no others.
    let sql = "SELECT concat_ws(' ', id, (total / 100.0)::numeric(20, 2)) FROM sales.purchase ORDER BY id::text COLLATE \"C\"";
    let expected: Vec<_> = orders
        .iter()
        .map(|(id, total)| format!("{id} {total}"))
        .collect();
    assert_eq!(shop.texts(sql).await, expected);
    assert!(orders.len() >= ORDERS as usize);
    for reason in ["total changed", "409"] {
        assert!(
            refused.contains_key(reason),
            "{reason} never happened: {refused:?}"
        );
    }
    for (what, sql) in [
        (
            "its lines do not add up",
            "SELECT count(*) FROM sales.purchase p JOIN (
                 SELECT purchase_id, sum(total) AS total, sum(discount) AS discount, sum(tax) AS tax
                 FROM sales.line GROUP BY 1) l ON l.purchase_id = p.id
             WHERE l.total <> p.goods OR l.discount <> p.discount OR l.tax > p.tax
                 OR p.total <> l.total - l.discount + coalesce(p.shipping, 0)",
        ),
        (
            "no lines",
            "SELECT count(*) FROM sales.purchase p
             WHERE NOT EXISTS (SELECT FROM sales.line WHERE purchase_id = p.id)",
        ),
        (
            "other goods are reserved",
            "SELECT count(*) FROM (
                 SELECT purchase_id, variant_id, quantity FROM sales.line WHERE sku <> 'CARD') l
             FULL JOIN inventory.reservation r ON r.order_id = l.purchase_id AND r.variant_id = l.variant_id
             WHERE l.quantity IS DISTINCT FROM r.quantity",
        ),
        (
            "more is reserved than there is",
            "SELECT count(*) FROM inventory.level v
             WHERE quantity < (SELECT coalesce(sum(quantity), 0) FROM inventory.reservation r
                 WHERE r.variant_id = v.variant_id)",
        ),
        (
            "another payment",
            "SELECT count(*) FROM sales.purchase p FULL JOIN payment.payment y ON y.id = p.payment_id
             WHERE y.purpose IS DISTINCT FROM 'sales.order/' || p.id OR y.minor IS DISTINCT FROM p.total",
        ),
        (
            "other codes are used",
            "SELECT count(*) FROM (
                 SELECT p.id, d ->> 'code' AS code FROM sales.purchase p, jsonb_array_elements(p.discounts) d) d
             FULL JOIN (SELECT u.order_id, c.code FROM promotion.coupon_use u JOIN promotion.coupon c ON c.id = u.coupon_id) u
                 ON u.order_id = d.id AND u.code = d.code
             WHERE u.code IS NULL OR d.code IS NULL",
        ),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }

    // SC-001 of the spec 048: each one can be calculated again when all settings are others.
    let forget = "TRUNCATE pricing.base_price, promotion.promotion, shipping.method, tax.country, tax.market CASCADE";
    sqlx::raw_sql(forget).execute(&db).await.unwrap();
    for id in orders.keys() {
        let again = calculate_again(&shop.database, id.parse().unwrap()).await;
        let again = again.unwrap();
        assert!(again.same, "{id}: {again:?}");
    }
}
