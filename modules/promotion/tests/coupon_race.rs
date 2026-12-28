//! FR-006, FR-007 and SC-001: orders use codes, at the same time and with failures. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Tx};
use promotion::api::{GiveBackCoupons, UseCoupons, discounts};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, in_hours, shop};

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

/// Saves an order, as O1 will do it.
struct PlaceOrder {
    order: i64,
    coupons: Vec<i64>,
    /// Something goes wrong after the coupons were used.
    fails: bool,
}

impl Command for PlaceOrder {
    const NAME: &'static str = "test.place_order";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let (order, coupons) = (self.order, self.coupons.clone());
        tx.run(&UseCoupons { order, coupons }).await?;
        if self.fails {
            return Err(CommandError::Conflict("no stock"));
        }
        Ok(())
    }
}

struct CancelOrder(i64);

impl Command for CancelOrder {
    const NAME: &'static str = "test.cancel_order";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.run(&GiveBackCoupons { order: self.0 }).await
    }
}

impl Shop {
    /// The result of an order of a visitor, such as `ok` or `coupons[0] used_up`.
    async fn order(&self, order: i64, coupons: &[i64], fails: bool) -> String {
        let coupons = coupons.to_vec();
        let place = PlaceOrder {
            order,
            coupons,
            fails,
        };
        let visitor = Caller::visitor("v");
        match self.database.execute(&visitor, &place).await {
            Ok(()) => "ok".to_owned(),
            Err(CommandError::Invalid(problems)) => {
                let problems = problems
                    .iter()
                    .map(|one| format!("{} {}", one.field, one.code));
                problems.collect::<Vec<_>>().join(", ")
            }
            Err(error) => error.to_string(),
        }
    }

    async fn cancel(&self, order: i64) {
        let visitor = Caller::visitor("v");
        let cancel = CancelOrder(order);
        self.database.execute(&visitor, &cancel).await.unwrap();
    }

    async fn used(&self, coupon: i64) -> i64 {
        let sql = format!("SELECT used FROM promotion.coupon WHERE id = {coupon}");
        self.number(&sql).await
    }

    /// No coupon has another number of uses than it has orders, and nobody waited for another one in a circle.
    async fn check_uses(&self) {
        let wrong = "SELECT count(*) FROM promotion.coupon c WHERE used <>
             (SELECT count(*) FROM promotion.coupon_use u WHERE u.coupon_id = c.id)";
        assert_eq!(self.number(wrong).await, 0);
        no_deadlocks(&self.db).await;
    }
}

/// A promotion with these codes, whose coupons have the IDs from 1 on.
async fn with_codes(db: &PgPool, codes: &[&str], uses: u32) -> Shop {
    let shop = shop(db).await;
    let id = shop
        .add("Early", json!({"percent": "10", "needs_code": true}))
        .await;
    let (status, _) = shop
        .coupons(&id, json!({"codes": codes, "uses": uses}))
        .await;
    assert_eq!(status, 200);
    shop
}

#[sqlx::test]
async fn an_order_uses_a_code_once(db: PgPool) {
    let shop = with_codes(&db, &["AAA", "BBB"], 2).await;
    let (_, a) = shop.priced("A", "100").await;
    let line = [(a.parse().unwrap(), 1)];
    let reason = async || {
        let cart = discounts(&shop.database, 1, None, &line, &["aaa"], None).await;
        serde_json::to_value(&cart.unwrap().codes[0]).unwrap()["reason"].clone()
    };
    assert_eq!(shop.order(1, &[1, 1], false).await, "ok");
    // The same order again, also when the code is used up or stopped.
    assert_eq!(shop.order(1, &[1], false).await, "ok");
    assert_eq!(shop.used(1).await, 1);
    // An order that fails has not used it.
    assert_eq!(shop.order(2, &[1], true).await, "no stock");
    assert_eq!(shop.used(1).await, 1);
    assert_eq!(reason().await, json!(null));
    assert_eq!(shop.order(3, &[1, 2], false).await, "ok");
    assert_eq!(reason().await, "used_up");
    assert_eq!(shop.order(4, &[2, 1], false).await, "coupons[1] used_up");
    assert_eq!((shop.used(1).await, shop.used(2).await), (2, 1));
    assert_eq!(shop.order(1, &[1], false).await, "ok");

    // Both coupons of the order come back, once.
    shop.cancel(3).await;
    shop.cancel(3).await;
    shop.cancel(99).await;
    assert_eq!((shop.used(1).await, shop.used(2).await), (1, 0));
    assert_eq!(shop.order(4, &[1], false).await, "ok");
    assert_eq!(shop.order(5, &[1], false).await, "coupons[0] used_up");
    // Uses do not get in the way of staff, who allow one more, and then less than are used.
    for (version, uses, expected) in [("1", 3, "ok"), ("2", 1, "coupons[0] used_up")] {
        let edit = json!({"version": version, "uses": uses});
        assert_eq!(shop.edit_coupon("1", &edit).await.0, 200);
        let order = 5 + i64::from(uses == 1);
        assert_eq!(shop.order(order, &[1], false).await, expected);
    }
    assert_eq!(shop.used(1).await, 3);
    let stop = json!({"version": "3", "stopped": true});
    assert_eq!(shop.edit_coupon("1", &stop).await.0, 200);
    assert_eq!(shop.order(7, &[1], false).await, "coupons[0] stopped");
    assert_eq!(shop.order(7, &[2, 99], false).await, "coupon not found");
    assert_eq!(shop.order(8, &[], false).await, "ok");
    shop.check_uses().await;
    let log = "SELECT string_agg(action, ' ' ORDER BY id) FROM kernel.change
         WHERE kind = 'promotion.coupon' AND record_id = 2";
    let log: String = sqlx::query_scalar(log).fetch_one(&db).await.unwrap();
    assert_eq!(log, "created used given_back");
}

#[sqlx::test]
async fn only_while_the_promotion_runs(db: PgPool) {
    let shop = with_codes(&db, &["AAA"], 5).await;
    for (starts_at, ends_at) in [
        (None, None),
        (Some(in_hours(1)), None),
        (Some(in_hours(-2)), Some(in_hours(-1))),
    ] {
        let version = "SELECT version FROM promotion.promotion";
        let version = shop.number(version).await.to_string();
        let edit = json!({"version": version, "name": "Early", "percent": "10",
            "starts_at": starts_at, "ends_at": ends_at});
        assert_eq!(shop.put("1", &edit).await.0, 200);
        assert_eq!(shop.order(1, &[1], false).await, "coupons[0] not_running");
    }
}

#[sqlx::test]
async fn a_code_with_100_uses_is_not_used_101_times(db: PgPool) {
    let shop = Arc::new(with_codes(&db, &["EARLY"], 100).await);
    let orders = (1..=200).map(|order| {
        let shop = Arc::clone(&shop);
        tokio::spawn(async move { shop.order(order, &[1], false).await })
    });
    let orders: Vec<_> = orders.collect();
    let mut results = BTreeMap::new();
    for order in orders {
        *results.entry(order.await.unwrap()).or_insert(0) += 1;
    }
    let expected = [
        ("coupons[0] used_up".to_owned(), 100),
        ("ok".to_owned(), 100),
    ];
    assert_eq!(results, BTreeMap::from(expected));
    assert_eq!(shop.used(1).await, 100);
    shop.check_uses().await;
}

#[sqlx::test]
async fn no_accepted_edit_of_a_coupon_is_lost(db: PgPool) {
    let shop = Arc::new(with_codes(&db, &["EARLY"], 1000).await);
    let callers: Vec<_> = (0..10)
        .map(|caller| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut saved = 0;
                while saved < 10 {
                    let (_, page) = shop.get("/promotions/1/coupons").await;
                    let now = &page["items"][0];
                    let uses = now["uses"].as_u64().unwrap() + 1;
                    let edit = json!({"version": now["version"], "uses": uses});
                    match shop.edit_coupon("1", &edit).await {
                        (200, _) => saved += 1,
                        (status, answer) => assert_eq!(status, 409, "{answer}"),
                    }
                    // Orders in between do not change the version, and do not lose their use.
                    let order = caller * 1000 + saved;
                    assert_eq!(shop.order(order, &[1], false).await, "ok");
                }
            })
        })
        .collect();
    for caller in callers {
        caller.await.unwrap();
    }
    let (_, page) = shop.get("/promotions/1/coupons").await;
    let coupon = &page["items"][0];
    assert_eq!(
        (&coupon["uses"], &coupon["version"]),
        (&json!(1100), &json!("101"))
    );
    shop.check_uses().await;
}

/// Each code goes to one of the callers, who send them in different orders.
#[sqlx::test]
async fn the_same_codes_from_many_callers(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for _ in 0..5 {
        let more = json!({"percent": "10", "needs_code": true});
        shop.add("Early", more).await;
    }
    for round in 0..10 {
        let callers = (0..5).map(|caller| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut codes: Vec<_> = (0..200).map(|n| format!("R{round}-{n}")).collect();
                codes.rotate_left(caller * 40);
                if caller % 2 == 0 {
                    codes.reverse();
                }
                let id = (caller + 1).to_string();
                shop.coupons(&id, json!({"codes": codes})).await.0
            })
        });
        let callers: Vec<_> = callers.collect();
        let mut results = Vec::new();
        for caller in callers {
            results.push(caller.await.unwrap());
        }
        results.sort_unstable();
        assert_eq!(results, [200, 422, 422, 422, 422]);
    }
    shop.check_uses().await;
}

#[sqlx::test]
async fn random_orders_at_the_same_time(db: PgPool) {
    let shop = Arc::new(with_codes(&db, &["AAA", "BBB", "CCC"], 7).await);
    let callers: Vec<_> = (0..10_i64)
        .map(|caller| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move {
                let mut dice = 0x1234_5678_9abc_def1_u64 ^ u64::try_from(caller * 7919).unwrap();
                let mut refused = 0;
                for _ in 0..60 {
                    dice ^= dice << 13;
                    dice ^= dice >> 7;
                    dice ^= dice << 17;
                    // Each has 5 orders of its own, and 2 that others have too.
                    let order = match dice % 7 {
                        own @ 0..5 => caller * 10 + i64::try_from(own).unwrap(),
                        shared => 1000 + i64::try_from(shared).unwrap(),
                    };
                    let coupons = [vec![1], vec![1, 2], vec![3, 2, 1], vec![2, 3], vec![3, 1]];
                    let coupons = &coupons[usize::try_from(dice / 7 % 5).unwrap()];
                    if (dice / 35).is_multiple_of(3) {
                        shop.cancel(order).await;
                        continue;
                    }
                    let fails = (dice / 105).is_multiple_of(4);
                    let result = shop.order(order, coupons, fails).await;
                    refused += i32::from(result.contains("used_up"));
                    let is_known = ["ok", "no stock"].contains(&result.as_str());
                    assert!(is_known || result.contains("used_up"), "{result}");
                }
                refused
            })
        })
        .collect();
    let mut watch = 0;
    while callers.iter().any(|caller| !caller.is_finished()) {
        let most = "SELECT max(used) FROM promotion.coupon";
        assert!(shop.number(most).await <= 7);
        watch += 1;
    }
    let mut refused = 0;
    for caller in callers {
        refused += caller.await.unwrap();
    }
    assert!(refused > 20 && watch > 5, "{refused} {watch}");
    shop.check_uses().await;
}
