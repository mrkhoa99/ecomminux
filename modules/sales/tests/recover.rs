//! Orders without a result for a long time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::hook::Hook;
use payment::api::{Answer, Answering, Ask, Provider, Reason, SetMethods, add_provider};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, Shop, body, follow, key, log, look, pay, place, shop, shop_with, state, viewer, with,
    work,
};

/// What the bank does at the moment.
const SILENT: u32 = 0;
const APPROVES: u32 = 1;
const DECLINES: u32 = 2;

#[derive(Default)]
struct Bank {
    mode: AtomicU32,
    asked: AtomicU32,
}

impl Bank {
    fn set(&self, mode: u32) {
        self.mode.store(mode, Ordering::Relaxed);
    }
    /// How often it was asked since the last time.
    fn asked(&self) -> u32 {
        self.asked.swap(0, Ordering::Relaxed)
    }
}

impl Provider for Bank {
    fn code(&self) -> &'static str {
        "bank"
    }
    fn description(&self) -> &'static str {
        "A bank that can be silent"
    }
    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let reference = ask.key.clone();
        let answer = match self.mode.load(Ordering::Relaxed) {
            APPROVES => Ok(Answer::Approved {
                reference,
                amount: ask.amount,
            }),
            DECLINES => Ok(Answer::Declined {
                reference: None,
                reason: Reason::Expired,
            }),
            _ => Err(CommandError::Temporary(Temporary::Outside)),
        };
        Box::pin(async { answer })
    }
    fn find<'a>(&'a self, _: &'a Database, _: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async { Ok(None) })
    }
}

struct WithBank(Arc<Bank>);

impl Module for WithBank {
    fn name(&self) -> &'static str {
        "bank"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["payment"]
    }
    fn hooks(&self) -> Vec<Hook> {
        let bank: Arc<dyn Provider> = self.0.clone();
        vec![add_provider(bank)]
    }
}

/// A shop with the silent bank, shirts, and a worker that has read the log up to its end.
async fn with_bank(db: &PgPool) -> (Shop, Arc<Bank>, String) {
    let bank = Arc::new(Bank::default());
    let shop = shop_with(db, vec![Box::new(WithBank(Arc::clone(&bank)))], true).await;
    let methods = json!([{"provider": "bank", "name": "Card"}]);
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    follow(&shop).await;
    (shop, bank, shirt)
}

async fn order(shop: &Shop, shirt: &str, provider: &str) -> String {
    shop.put_in(ANNA, shirt, 1).await;
    shop.to_paris(ANNA).await;
    let payment = json!({"payment": {"provider": provider, "token": "approve"}});
    let (status, answer) = place(shop, ANNA, with(body("35.00"), payment)).await;
    assert_eq!(status, 200, "{answer}");
    answer["number"].as_str().unwrap().to_owned()
}

async fn sql(shop: &Shop, sql: &'static str) {
    sqlx::raw_sql(sql).execute(&shop.db).await.unwrap();
}

const WATCHING: &str =
    "SELECT count(*) FROM kernel.job WHERE kind = 'sales.watch' AND state = 'waiting'";

/// The other jobs were given up or removed, so nobody else works on the order.
#[sqlx::test]
async fn an_order_that_everybody_has_forgotten(db: PgPool) {
    let (shop, bank, shirt) = with_bank(&db).await;
    for (id, mode, end) in [
        (1, APPROVES, "confirmed 1 0"),
        (2, DECLINES, "cancelled payment_declined 0 0"),
    ] {
        bank.set(SILENT);
        bank.asked();
        order(&shop, &shirt, "bank").await;
        follow(&shop).await;
        sql(&shop, "DELETE FROM kernel.job WHERE kind <> 'sales.watch'").await;
        // Nobody looks before an hour is over.
        let soon = "SELECT count(*) FROM kernel.job WHERE next_at < now() + interval '59 minutes'";
        assert_eq!(shop.number(soon).await, 0);
        // The bank is silent for days.
        for _ in 0..3 {
            look(&shop).await;
        }
        assert_eq!(
            (state(&shop, id).await, bank.asked()),
            ("pending 1 0".to_owned(), 3)
        );
        assert_eq!(shop.number(WATCHING).await, 1);
        bank.set(mode);
        look(&shop).await;
        assert_eq!(state(&shop, id).await, end);
        assert_eq!(shop.number(WATCHING).await, 0, "it has stopped looking");
    }
    assert_eq!(
        log(&shop).await,
        ["1 created", "1 confirmed", "2 created", "2 cancelled"]
    );
}

/// The payment has its result, but the job that finishes the order was given up.
#[sqlx::test]
async fn only_the_order_is_left(db: PgPool) {
    let (shop, bank, shirt) = with_bank(&db).await;
    bank.set(APPROVES);
    order(&shop, &shirt, "bank").await;
    work(&shop).await;
    follow(&shop).await;
    sql(&shop, "DELETE FROM kernel.job WHERE kind = 'sales.finish'").await;
    assert_eq!(
        (state(&shop, 1).await, bank.asked()),
        ("pending 1 0".to_owned(), 1)
    );
    look(&shop).await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    assert_eq!(bank.asked(), 0, "the result was known");
}

#[sqlx::test]
async fn a_finished_order_needs_no_look(db: PgPool) {
    let (shop, bank, shirt) = with_bank(&db).await;
    let number = order(&shop, &shirt, "bank").await;
    follow(&shop).await;
    bank.set(APPROVES);
    pay(&shop, ANNA, &number).await;
    bank.asked();
    assert_eq!(shop.number(WATCHING).await, 1);
    look(&shop).await;
    assert_eq!((shop.number(WATCHING).await, bank.asked()), (0, 0));
    // An order that is finished before the worker sees it gets no job.
    let number = order(&shop, &shirt, "bank").await;
    pay(&shop, ANNA, &number).await;
    follow(&shop).await;
    assert_eq!(shop.number(WATCHING).await, 0);
    assert_eq!(
        log(&shop).await,
        ["1 created", "1 confirmed", "2 created", "2 confirmed"]
    );
}

/// The worker gives up a job after some attempts. For this one, that is weeks.
#[sqlx::test]
async fn the_shop_looks_for_more_than_a_month(db: PgPool) {
    let (shop, _, shirt) = with_bank(&db).await;
    order(&shop, &shirt, "bank").await;
    follow(&shop).await;
    // 30 days with an attempt every hour.
    sql(&shop, "UPDATE kernel.job SET attempts = 720").await;
    look(&shop).await;
    assert_eq!(shop.number(WATCHING).await, 1);
}

/// More than one page of orders from before this version.
#[sqlx::test]
async fn orders_from_before(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    order(&shop, &shirt, "test").await;
    sql(
        &shop,
        "INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
             prices_include_tax, email, name, street, city, country, discounts, taxes, payment_id, state, finished_at)
         SELECT 'old ' || n, 'visitor x', 1, 1, 'EUR', 100, 0, 0, 100, true, 'a@example.com', 'A', 'B', 'C', 'FR', '[]', '[]',
             1000000 + n, CASE n % 2 WHEN 0 THEN 'pending' ELSE 'confirmed' END, CASE n % 2 WHEN 1 THEN now() END
         FROM generate_series(2, 1201) n",
    )
    .await;
    // Only the new follower, as if the other one had been there before.
    let database = &shop.database;
    let mut followers = shop.registry.followers().iter();
    let new = followers.find(|one| one.name() == "sales.open").unwrap();
    new.build(database).await.unwrap();
    let now = "SELECT count(*) FROM kernel.job WHERE kind = 'sales.watch' AND next_at <= now()";
    assert_eq!(shop.number(now).await, 601);
}

#[sqlx::test]
async fn staff_see_and_try_a_stuck_order(db: PgPool) {
    let (shop, bank, shirt) = with_bank(&db).await;
    for _ in 0..4 {
        order(&shop, &shirt, "bank").await;
    }
    // The last one is new, and nobody has to look at it yet.
    sql(
        &shop,
        "UPDATE sales.purchase SET created_at = now() - interval '61 minutes' WHERE id < 4;
         UPDATE sales.purchase SET created_at = now() - interval '59 minutes' WHERE id = 4",
    )
    .await;
    let staff = key(&shop, &["sales.view", "sales.edit"]).await;
    let request = async |method: &str, address: &str| {
        let who = Some(("Authorization", &*staff));
        shop.request(who, method, address, None, &Value::Null).await
    };
    let ids = |list: &Value| -> Vec<String> {
        let all = list["items"].as_array().unwrap().iter();
        all.map(|one| one["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (status, list) = request("GET", "admin/sales/stuck-orders").await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(ids(&list), ["1", "2", "3"]);
    let first = &list["items"][0];
    assert_eq!(first["state"], "pending");
    assert_eq!(first["payment_now"]["provider"], "bank");
    assert_eq!(first["payment_now"]["state"], "new");
    assert!(
        !list.to_string().contains("approve"),
        "the token is a secret"
    );
    let (_, page) = request("GET", "admin/sales/stuck-orders?limit=2").await;
    assert_eq!(ids(&page), ["1", "2"]);
    let next = page["next"].as_str().unwrap();
    let (_, page) = request(
        "GET",
        &format!("admin/sales/stuck-orders?limit=2&after={next}"),
    )
    .await;
    assert_eq!(ids(&page), ["3"]);

    // The bank is still silent.
    bank.asked();
    let (status, answer) = request("POST", "admin/sales/orders/2/recover").await;
    assert_eq!((status, &answer["state"]), (200, &json!("pending")));
    assert_eq!(bank.asked(), 1);
    bank.set(DECLINES);
    let (_, answer) = request("POST", "admin/sales/orders/2/recover").await;
    let end = (&answer["id"], &answer["state"], &answer["reason"]);
    assert_eq!(end, (&json!("2"), &json!("cancelled"), &json!("expired")));
    assert_eq!(state(&shop, 2).await, "cancelled payment_declined 0 0");
    let (_, again) = request("POST", "admin/sales/orders/2/recover").await;
    assert_eq!(again, answer);
    assert_eq!(
        ids(&request("GET", "admin/sales/stuck-orders").await.1),
        ["1", "3"]
    );
    assert_eq!(
        request("POST", "admin/sales/orders/99/recover").await.0,
        404
    );

    // A payment that is gone does not hide the order.
    sql(&shop, "DELETE FROM payment.payment WHERE id = 1").await;
    let (status, list) = request("GET", "admin/sales/stuck-orders").await;
    assert_eq!(
        (status, &list["items"][0]["payment_now"]),
        (200, &Value::Null)
    );
}

#[sqlx::test]
async fn only_some_staff_may_try(db: PgPool) {
    let (shop, bank, shirt) = with_bank(&db).await;
    order(&shop, &shirt, "bank").await;
    let reader = viewer(&shop).await;
    let try_it = "admin/sales/orders/1/recover";
    let who = Some(("Authorization", &*reader));
    assert_eq!(
        shop.request(who, "POST", try_it, None, &Value::Null)
            .await
            .0,
        403
    );
    assert_eq!(shop.send(ANNA, "POST", try_it, Value::Null).await.0, 401);
    assert_eq!(
        shop.send(ANNA, "GET", "admin/sales/stuck-orders", Value::Null)
            .await
            .0,
        401
    );
    assert_eq!(bank.asked(), 0);
}
