//! The result of a payment finishes the order. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use ecomminux_kernel::Module;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use ecomminux_worker::Worker;
use payment::api::{Answer, Answering, Ask, Provider, SetMethods, add_provider, settle};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, euro, follow, log, pay, place, placed, read_own, saved, shop, shop_with,
    state, with, work,
};
use tokio::task::JoinSet;

/// The last shirt, with a code that can be used once.
async fn ready(shop: &Shop) -> String {
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let last = "UPDATE inventory.level SET quantity = 1";
    sqlx::raw_sql(last).execute(&shop.db).await.unwrap();
    shop.promotion("Winter", "10", &["WINTER"], Some(1)).await;
    shirt
}

/// Orders it with this token, and gives the number.
async fn order(shop: &Shop, guest: &str, shirt: &str, provider: &str, token: &str) -> String {
    shop.put_in(guest, shirt, 1).await;
    shop.to_paris(guest).await;
    let codes = json!({"codes": ["WINTER"]});
    shop.choose(guest, "codes", codes).await;
    let payment = json!({"payment": {"provider": provider, "token": token}});
    let (status, answer) = place(shop, guest, with(body("32.00"), payment)).await;
    assert_eq!(status, 200, "{answer}");
    answer["number"].as_str().unwrap().to_owned()
}

fn result(id: &str, number: &str, state: &str, reason: Value) -> (u16, Value) {
    let answer = json!({"id": id, "number": number, "state": state, "reason": reason, "url": null, "to_pay": null});
    (200, answer)
}

#[sqlx::test]
async fn an_approved_payment(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    let number = order(&shop, ANNA, &shirt, "test", "approve").await;
    assert_eq!(state(&shop, 1).await, "pending 1 1");
    let (_, before) = read_own(&shop, ANNA, &number).await;
    assert_eq!(
        (&before["finished_at"], &before["cancel_reason"]),
        (&Value::Null, &Value::Null)
    );

    // Reads the log from its end from now on.
    follow(&shop).await;
    let confirmed = result("1", &number, "confirmed", Value::Null);
    assert_eq!(pay(&shop, ANNA, &number).await, confirmed);
    assert_eq!(state(&shop, 1).await, "confirmed 1 1");
    let (_, order) = read_own(&shop, ANNA, &number).await;
    assert_eq!(
        (&order["state"], &order["cancel_reason"]),
        (&json!("confirmed"), &Value::Null)
    );
    assert!(order["finished_at"].as_str() > order["created_at"].as_str());
    // Asking again changes nothing, and neither does the worker.
    assert_eq!(pay(&shop, ANNA, &number).await, confirmed);
    follow(&shop).await;
    // The buyer was faster, so the worker has nothing to do.
    let jobs = "SELECT count(*) FROM kernel.job WHERE kind = 'sales.finish'";
    assert_eq!(shop.number(jobs).await, 0);
    work(&shop).await;
    assert_eq!(read_own(&shop, ANNA, &number).await.1, order);
    assert_eq!(log(&shop).await, ["1 created", "1 confirmed"]);
}

/// Such as an order that staff has cancelled while the bank was thinking.
#[sqlx::test]
async fn a_late_result_does_not_open_a_finished_order(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    let number = order(&shop, ANNA, &shirt, "test", "approve").await;
    let cancel =
        "UPDATE sales.purchase SET state = 'cancelled', cancel_reason = 'payment_declined',
         finished_at = now()";
    sqlx::raw_sql(cancel).execute(&db).await.unwrap();
    let cancelled = result("1", &number, "cancelled", Value::Null);
    assert_eq!(pay(&shop, ANNA, &number).await, cancelled);
    assert_eq!(log(&shop).await, ["1 created"]);
}

#[sqlx::test]
async fn a_declined_payment(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    let number = order(&shop, ANNA, &shirt, "test", "not_enough_money").await;
    let cancelled = result("1", &number, "cancelled", json!("not_enough_money"));
    assert_eq!(pay(&shop, ANNA, &number).await, cancelled);
    assert_eq!(state(&shop, 1).await, "cancelled payment_declined 0 0");
    assert_eq!(pay(&shop, ANNA, &number).await, cancelled);
    let (_, read) = read_own(&shop, ANNA, &number).await;
    assert_eq!(read["cancel_reason"], "payment_declined");
    assert_eq!(log(&shop).await, ["1 created", "1 cancelled"]);
    // The last shirt and the only use of the code are free for somebody else.
    let number = order(&shop, BEN, &shirt, "test", "approve").await;
    let confirmed = result("2", &number, "confirmed", Value::Null);
    assert_eq!(pay(&shop, BEN, &number).await, confirmed);
    assert_eq!(state(&shop, 2).await, "confirmed 1 1");
}

/// It wants the buyer to confirm each payment on a page of the bank.
struct CarefulBank;

impl Provider for CarefulBank {
    fn code(&self) -> &'static str {
        "careful"
    }
    fn description(&self) -> &'static str {
        "A bank with a page"
    }
    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        let answer = Answer::Waiting {
            reference: ask.key.clone(),
            url: Some("https://bank.example/confirm".to_owned()),
        };
        Box::pin(async { Ok(answer) })
    }
    fn find<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async { self.pay(database, ask).await.map(Some) })
    }
}

struct Bank;

impl Module for Bank {
    fn name(&self) -> &'static str {
        "careful_bank"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["payment"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_provider(Arc::new(CarefulBank))]
    }
}

#[sqlx::test]
async fn a_payment_without_a_result(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Bank)], true).await;
    let careful = json!([{"provider": "careful", "name": "Card"}]);
    let methods = json!({"market": "1", "version": "1", "methods": careful});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = ready(&shop).await;
    // Reads the log from its end from now on.
    follow(&shop).await;
    let number = order(&shop, ANNA, &shirt, "careful", "a").await;
    let (status, answer) = pay(&shop, ANNA, &number).await;
    assert_eq!((status, &answer["state"]), (200, &json!("pending")));
    assert_eq!(answer["url"], "https://bank.example/confirm");
    // "Waiting" is in the change log too, but it is no result.
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "pending 1 1");
    assert_eq!(log(&shop).await, ["1 created"]);
    let jobs = "SELECT count(*) FROM kernel.job WHERE kind = 'sales.finish'";
    assert_eq!(shop.number(jobs).await, 0);
}

#[sqlx::test]
async fn an_order_that_costs_nothing_is_confirmed_at_once(db: PgPool) {
    let shop = shop(&db).await;
    let card = shop
        .sold("CARD", "30", json!({"delivery": "gift_card"}))
        .await;
    shop.promotion("Free", "100", &[], None).await;
    shop.put_in(ANNA, &card, 1).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    let (_, answer) = place(&shop, ANNA, body("0.00")).await;
    let number = answer["number"].as_str().unwrap();
    assert_eq!(log(&shop).await, ["1 created", "1 confirmed"]);
    let (_, order) = read_own(&shop, ANNA, number).await;
    assert_eq!(order["state"], "confirmed");
    assert!(order["finished_at"].is_string());
    assert_eq!(
        pay(&shop, ANNA, number).await,
        result("1", number, "confirmed", Value::Null)
    );
}

#[sqlx::test]
async fn an_order_of_somebody_else(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    let number = order(&shop, ANNA, &shirt, "test", "approve").await;
    let (status, mut other) = pay(&shop, BEN, &number).await;
    let (_, mut none) = pay(&shop, BEN, "222-222-222").await;
    assert_eq!(status, 404);
    for answer in [&mut other, &mut none] {
        answer["request_id"].take();
    }
    assert_eq!(other, none);
    // The bank was not asked.
    let new = "SELECT count(*) FROM payment.payment WHERE state = 'new'";
    assert_eq!(shop.number(new).await, 1);
}

/// Nobody asks about these orders, because their pages are closed.
#[sqlx::test]
async fn the_page_is_closed(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    // Reads the log from its end from now on.
    follow(&shop).await;
    order(&shop, ANNA, &shirt, "test", "decline").await;
    // The job of the payment, then the follower, then the job of the order.
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "pending 1 1");
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "cancelled payment_declined 0 0");
    order(&shop, BEN, &shirt, "test", "approve").await;
    work(&shop).await;
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(state(&shop, 2).await, "confirmed 1 1");
    assert_eq!(
        log(&shop).await,
        ["1 created", "1 cancelled", "2 created", "2 confirmed"]
    );
}

/// Three orders. The first cannot be finished, because the goods in its table are wrong.
#[sqlx::test]
async fn one_broken_order_does_not_stop_the_others(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    follow(&shop).await;
    for _ in 0..3 {
        shop.put_in(ANNA, &shirt, 1).await;
        shop.to_paris(ANNA).await;
        let decline = json!({"payment": {"provider": "test", "token": "decline"}});
        assert_eq!(
            place(&shop, ANNA, with(body("35.00"), decline)).await.0,
            200
        );
    }
    sqlx::raw_sql(
        "CREATE FUNCTION broken() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE 'on purpose'; END $$;
         CREATE TRIGGER t BEFORE DELETE ON inventory.reservation
             FOR EACH ROW WHEN (OLD.order_id = 1) EXECUTE FUNCTION broken();",
    )
    .execute(&db)
    .await
    .unwrap();
    work(&shop).await;
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(
        state(&shop, 1).await,
        "pending 1 0",
        "everything or nothing"
    );
    for id in [2, 3] {
        assert_eq!(state(&shop, id).await, "cancelled payment_declined 0 0");
    }
    // After the repair, the job ends well.
    let repair = "DROP TRIGGER t ON inventory.reservation";
    sqlx::raw_sql(repair).execute(&db).await.unwrap();
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "cancelled payment_declined 0 0");
}

/// The shop gets this version, and has old orders already. More than one page of them.
#[sqlx::test]
async fn orders_from_before(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    order(&shop, ANNA, &shirt, "test", "approve").await;
    // Old orders with a payment that is declined, still open, or approved.
    sqlx::raw_sql(
        "INSERT INTO payment.payment (purpose, market_id, provider, test, minor, currency, token, state, reference, reason)
         SELECT 'sales.order/' || n, 1, 'test', true, 100, 'EUR', CASE n % 3 WHEN 1 THEN 'a' END,
             (ARRAY['declined', 'new', 'approved'])[n % 3 + 1], CASE n % 3 WHEN 2 THEN 'old-' || n END,
             CASE n % 3 WHEN 0 THEN 'declined' END
         FROM generate_series(2, 1300) n;
         INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
             prices_include_tax, email, name, street, city, country, discounts, taxes, payment_id)
         SELECT 'old ' || n, 'visitor x', 1, 1, 'EUR', 100, 0, 0, 100, true, 'a@example.com', 'A', 'B', 'C', 'FR', '[]', '[]', n
         FROM generate_series(2, 1300) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    follow(&shop).await;
    work(&shop).await;
    let count =
        "SELECT concat_ws(' ', state, count(*)) FROM sales.purchase GROUP BY state ORDER BY state";
    assert_eq!(
        shop.texts(count).await,
        ["cancelled 433", "confirmed 433", "pending 434"]
    );
}

/// Buyers, copies of the job, and repeats.
#[sqlx::test]
async fn twenty_callers_finish_an_order_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let shirt = ready(&shop).await;
    follow(&shop).await;
    let numbers = "UPDATE inventory.level SET quantity = 2";
    sqlx::raw_sql(numbers).execute(&db).await.unwrap();
    for round in 1..=10 {
        let token = if round % 2 == 0 { "approve" } else { "decline" };
        // A code that never runs out would hide a second return, so its use is counted.
        let again = "UPDATE promotion.coupon SET uses = 100; UPDATE inventory.level SET quantity = quantity + 1";
        sqlx::raw_sql(again).execute(&db).await.unwrap();
        let number = order(&shop, ANNA, &shirt, "test", token).await;
        // The result is known before, so that all callers really meet at the order.
        settle(&shop.database, round).await.unwrap();
        follow(&shop).await;
        let mut callers = JoinSet::new();
        for caller in 0..20 {
            let (shop, number) = (Arc::clone(&shop), number.clone());
            callers.spawn(async move {
                if caller == 0 {
                    work(&shop).await;
                } else {
                    let (status, answer) = pay(&shop, ANNA, &number).await;
                    assert_eq!(status, 200, "{answer}");
                    assert_ne!(answer["state"], "pending");
                }
            });
        }
        callers.join_all().await;
        assert!(!state(&shop, round).await.starts_with("pending"));
    }
    let twice = "SELECT count(*) FROM (SELECT FROM kernel.change WHERE kind = 'sales.order'
         GROUP BY record_id HAVING count(*) <> 2) t";
    assert_eq!(shop.number(twice).await, 0);
    // The counters are as many as the rows, so nothing was given back twice.
    assert_eq!(shop.number("SELECT reserved FROM inventory.level").await, 5);
    assert_eq!(shop.number("SELECT used FROM promotion.coupon").await, 5);
    assert_eq!(saved(&shop).await[2..4], [5, 5]);
}

/// The buyer confirms the payment at the bank and closes the page.
#[sqlx::test]
async fn a_notice_finishes_the_order(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = ready(&shop).await;
    follow(&shop).await;
    let number = order(&shop, ANNA, &shirt, "test", "confirm").await;
    let (_, answer) = pay(&shop, ANNA, &number).await;
    assert_eq!(answer["state"], "pending");
    // Only jobs without a pause run from here on.
    let worker = Worker::new(shop.database.clone(), &shop.registry);
    follow(&shop).await;
    worker.run_waiting_jobs().await;
    assert_eq!(state(&shop, 1).await, "pending 1 1");
    let sql = "SELECT reference FROM payment.payment";
    let notice = json!({"reference": shop.texts(sql).await[0]});
    let address = "payment/notices/test";
    let sent = shop.request(None, "POST", address, None, &notice).await;
    assert_eq!(sent, (200, json!({})));
    worker.run_waiting_jobs().await;
    follow(&shop).await;
    worker.run_waiting_jobs().await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 1");
    assert_eq!(log(&shop).await, ["1 created", "1 confirmed"]);
}

/// As if a proxy let nobody from the internet manage the shop.
#[sqlx::test]
async fn a_guest_buys_without_the_addresses_of_staff(db: PgPool) {
    use axum::extract::Request;
    use axum::http::StatusCode;
    use axum::middleware::{Next, from_fn};
    use axum::response::IntoResponse;

    let mut shop = shop(&db).await;
    let mug = shop.sold("MUG", "30", json!({})).await;
    let proxy = async |request: Request, next: Next| {
        if request.uri().path().starts_with("/v1/admin/") {
            return StatusCode::FORBIDDEN.into_response();
        }
        next.run(request).await
    };
    shop.router = shop.router.layer(from_fn(proxy));
    let staff = shop.send(ANNA, "GET", "admin/sales/orders", Value::Null);
    assert_eq!(staff.await.0, 403);

    shop.put_in(ANNA, &mug, 1).await;
    shop.to_paris(ANNA).await;
    let number = placed(&shop, ANNA, "35.00").await;
    assert_eq!(pay(&shop, ANNA, &number).await.0, 200);
    let (status, order) = read_own(&shop, ANNA, &number).await;
    assert_eq!((status, &order["total"]), (200, &euro("35.00")), "{order}");
}
