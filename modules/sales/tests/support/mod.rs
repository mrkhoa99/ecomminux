//! The shop of the checkout, with payments and orders. The tests use it over HTTP, as guests and staff do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../../checkout/tests/support/mod.rs"]
mod base;

use std::sync::Arc;
use std::time::Duration;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use ecomminux_kernel::Module;
use ecomminux_kernel::change::ReaderError;
use ecomminux_worker::Worker;
use payment::Payments;
use payment::api::SetMethods;
use sales::Sales;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;

#[allow(unused_imports, reason = "not every test file needs everything")]
pub(crate) use base::{ANNA, BEN, Shop, TEST, euro, mistakes};

/// The test provider is offered, France has taxes, and Standard costs EUR 5.00.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new(), true).await
}

pub(crate) async fn shop_with(
    db: &PgPool,
    mut more: Vec<Box<dyn Module>>,
    prices_include_tax: bool,
) -> Shop {
    more.push(Box::new(Sales));
    more.push(Box::new(Payments));
    let shop = base::shop_with(db, more).await;
    if shop.number("SELECT count(*) FROM payment.market").await == 0 {
        shop.ready(prices_include_tax).await;
        let methods = json!({"market": "1", "methods": [{"provider": "test", "name": "Card"}]});
        shop.run::<SetMethods>(methods).await.unwrap();
    }
    shop
}

/// The text of one of many guests.
pub(crate) fn visitor(number: u32) -> String {
    format!("{number:064x}")
}

/// A complete request with this total.
pub(crate) fn body(total: &str) -> Value {
    json!({
        "total": euro(total),
        "email": "ada@example.com",
        "name": "Ada Example",
        "street": "1 Long Road",
        "city": "Paris",
        "payment": {"provider": "test", "token": "approve"},
    })
}

/// The same with other fields.
pub(crate) fn with(mut body: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().unwrap() {
        body[name] = value.clone();
    }
    body
}

pub(crate) const ORDERS: &str = "sales/channels/eu_web/orders";

pub(crate) async fn place(shop: &Shop, guest: &str, body: Value) -> (u16, Value) {
    shop.send(guest, "POST", ORDERS, body).await
}

/// Orders the cart for this total, and gives the number.
pub(crate) async fn placed(shop: &Shop, guest: &str, total: &str) -> String {
    let (status, answer) = place(shop, guest, body(total)).await;
    assert_eq!(status, 200, "{answer}");
    answer["number"].as_str().unwrap().to_owned()
}

pub(crate) async fn read_own(shop: &Shop, guest: &str, number: &str) -> (u16, Value) {
    let address = format!("sales/my-orders/{number}");
    shop.send(guest, "GET", &address, Value::Null).await
}

/// The key of an app that may see orders.
pub(crate) async fn viewer(shop: &Shop) -> String {
    key(shop, &["sales.view"]).await
}

/// The key of an app with these permissions. In one shop, each list of permissions only once.
pub(crate) async fn key(shop: &Shop, permissions: &[&str]) -> String {
    let database = &shop.database;
    let name = permissions.join(" ");
    let caller = database.execute(&TEST, &AddApp { name }).await.unwrap();
    let role = AddRole {
        name: permissions.join(" "),
        permissions: permissions.iter().map(|&one| one.to_owned()).collect(),
    };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    format!("Bearer {}", key.reveal())
}

/// How many rows each part of an order has: orders, lines, reservations, used codes, payments and their jobs.
pub(crate) async fn saved(shop: &Shop) -> [i64; 6] {
    let mut counts = [0; 6];
    for (count, table) in counts.iter_mut().zip([
        "sales.purchase",
        "sales.line",
        "inventory.reservation",
        "promotion.coupon_use",
        "payment.payment",
        "kernel.job",
    ]) {
        *count = shop.number(&format!("SELECT count(*) FROM {table}")).await;
    }
    counts
}

/// Something that happens after the totals were checked, and before the order is saved: the order waits for the cart, which this holds.
pub(crate) async fn place_while(
    shop: &Arc<Shop>,
    guest: &'static str,
    body: Value,
    sql: &str,
) -> (u16, Value) {
    let mut other = shop.db.begin().await.unwrap();
    let lock = "SELECT FROM cart.cart FOR UPDATE";
    sqlx::raw_sql(lock).execute(&mut *other).await.unwrap();
    let own = Arc::clone(shop);
    let order = tokio::spawn(async move { place(&own, guest, body).await });
    let waiting = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    let mut rounds = 0;
    while shop.number(waiting).await == 0 {
        assert!(!order.is_finished(), "{:?}", order.await);
        rounds += 1;
        assert!(rounds < 500, "the order does not wait for the cart");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let sql = AssertSqlSafe(sql.to_owned());
    sqlx::raw_sql(sql).execute(&mut *other).await.unwrap();
    other.commit().await.unwrap();
    order.await.unwrap()
}

/// Asks for the payment, as the page of the buyer does.
pub(crate) async fn pay(shop: &Shop, guest: &str, number: &str) -> (u16, Value) {
    let address = format!("sales/my-orders/{number}/payment");
    shop.send(guest, "POST", &address, json!({})).await
}

/// A worker reads the change log up to its end, as it does all the time in a shop.
pub(crate) async fn follow(shop: &Shop) {
    for follower in shop.registry.followers() {
        let (name, kinds) = (follower.name(), follower.kinds());
        let reader = shop.database.reader(name, kinds).await.unwrap();
        let mut reader = reader.unwrap();
        loop {
            match reader.next(500).await {
                Ok(batch) if batch.is_empty() => break,
                Ok(batch) => follower.update(&mut reader, &batch).await.unwrap(),
                Err(ReaderError::MustRebuild) => {
                    reader.begin_rebuild().await.unwrap();
                    follower.build(&shop.database).await.unwrap();
                    reader.finish_rebuild().await.unwrap();
                }
                Err(error) => panic!("{error}"),
            }
        }
    }
}

/// A worker does what is waiting, as if all pauses were over.
pub(crate) async fn work(shop: &Shop) {
    // Not the job that looks at old orders. It would hide mistakes of the others, see `look`.
    let now = "UPDATE kernel.job SET next_at = CASE kind WHEN 'sales.watch' THEN 'infinity' ELSE now() END;
         UPDATE payment.payment SET busy_until = NULL WHERE busy_until IS NOT NULL";
    sqlx::raw_sql(now).execute(&shop.db).await.unwrap();
    let worker = Worker::new(shop.database.clone(), &shop.registry);
    worker.run_waiting_jobs().await;
}

/// An hour later, with only the job that looks at old orders.
pub(crate) async fn look(shop: &Shop) {
    let later = "UPDATE kernel.job SET next_at = CASE kind WHEN 'sales.watch' THEN now() ELSE 'infinity' END;
         UPDATE payment.payment SET busy_until = NULL WHERE busy_until IS NOT NULL";
    sqlx::raw_sql(later).execute(&shop.db).await.unwrap();
    let worker = Worker::new(shop.database.clone(), &shop.registry);
    worker.run_waiting_jobs().await;
}

/// The state of an order with the reason, and what it holds: pieces and used codes.
pub(crate) async fn state(shop: &Shop, id: i64) -> String {
    let sql = format!(
        "SELECT concat_ws(' ', state, cancel_reason,
             (SELECT coalesce(sum(quantity), 0) FROM inventory.reservation WHERE order_id = p.id),
             (SELECT count(*) FROM promotion.coupon_use WHERE order_id = p.id))
         FROM sales.purchase p WHERE id = {id}"
    );
    shop.texts(&sql).await.remove(0)
}

/// The change log of orders, such as `1 confirmed`.
pub(crate) async fn log(shop: &Shop) -> Vec<String> {
    let sql = "SELECT concat_ws(' ', record_id, action) FROM kernel.change
         WHERE kind = 'sales.order' ORDER BY id";
    shop.texts(sql).await
}
