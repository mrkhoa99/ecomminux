//! SC-001: random refunds, with failures. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use payment::api::{MoveAnswer, MoveKind};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::Fault::{LostAnswer, LostRequest, Nothing};
use support::{money, shop};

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

#[sqlx::test]
async fn the_bank_and_the_shop_agree(db: PgPool) {
    let shop = shop(&db).await;
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut payments = Vec::new();
    for place in 0..150 {
        let holds = place % 3 == 0;
        shop.bank.holds_first.store(holds, Ordering::Relaxed);
        let id = shop.paid(&format!("a/{place}")).await;
        payments.push((id, holds));
    }
    let (mut saved, mut refused) = (0, 0);
    while saved < 1000 {
        let place = usize::try_from(random.below(150)).unwrap();
        let (id, holds) = payments[place];
        let cents = 1 + random.below(250);
        let amount = format!("{}.{:02}", cents / 100, cents % 100);
        let body = json!({"amount": money(&amount, "EUR")});
        let what = if holds && random.below(4) == 0 {
            "capture"
        } else {
            "refunds"
        };
        match shop.move_with(id, what, &body).await.0 {
            200 => saved += 1,
            status => {
                assert!(status == 409 || status == 422, "{status}");
                refused += 1;
            }
        }
        if random.below(5) == 0 {
            shop.bank
                .next
                .lock()
                .unwrap()
                .push_back(MoveAnswer::Refused);
        }
        if random.below(6) == 0 {
            let faults = [Nothing, LostRequest, LostAnswer, LostRequest];
            let faults: Vec<_> = (0..random.below(6))
                .map(|_| faults[usize::try_from(random.below(4)).unwrap()])
                .collect();
            shop.bank.fail(&faults);
            shop.work().await;
        }
        // Refunds use the payments up, so new ones come.
        if random.below(6) == 0 {
            shop.bank.holds_first.store(false, Ordering::Relaxed);
            shop.bank.faults.lock().unwrap().clear();
            payments[place] = (shop.paid(&format!("b/{saved}/{refused}")).await, false);
        }
    }
    shop.bank.faults.lock().unwrap().clear();
    for _ in 0..3 {
        shop.work().await;
    }
    let left = "SELECT count(*) FROM payment.move WHERE state NOT IN ('done', 'refused')";
    assert_eq!(shop.number(left).await, 0);
    let sql = "SELECT p.key::text, m.kind = 'refund', sum(m.minor)::bigint FROM payment.move m JOIN payment.payment p ON p.id = m.payment_id
         WHERE m.state = 'done' GROUP BY 1, 2";
    let shop_says: Vec<(String, bool, i64)> = sqlx::query_as(sql).fetch_all(&db).await.unwrap();
    let shop_says: HashMap<_, _> = shop_says
        .into_iter()
        .map(|(key, is_refund, sum)| ((key, is_refund), sum))
        .collect();
    let mut bank_says = HashMap::new();
    for (key, kind, minor) in shop.bank.moved() {
        *bank_says
            .entry((key, kind == MoveKind::Refund))
            .or_insert(0) += minor;
    }
    println!(
        "{saved} saved, {refused} refused by the shop, {} sums",
        bank_says.len()
    );
    assert!(refused > 100 && bank_says.len() > 100);
    assert_eq!(shop_says, bank_says);
    for ((key, is_refund), sum) in &bank_says {
        let sql =
            format!("SELECT holds_first::int::bigint FROM payment.payment WHERE key = '{key}'");
        let is_held = shop.number(&sql).await == 1;
        let most = match (is_refund, is_held) {
            (true, true) => bank_says[&(key.clone(), false)],
            _ => 1200,
        };
        assert!(*sum <= most, "{key} {is_refund} {sum}");
    }
}
