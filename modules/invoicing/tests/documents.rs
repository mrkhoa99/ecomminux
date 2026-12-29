//! Invoices and credit notes. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::Module;
use ecomminux_worker::Worker;
use invoicing::Invoicing;
use payment::api::{NewRefund, SetMethods};
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, euro, follow, key, mistakes, pay, place, shop_with, with, work,
};
use tax::api::SetProductTaxClass;

struct Ready {
    shop: Shop,
    staff: String,
    shirt: String,
    /// It has a lower tax.
    book: String,
}

async fn ready(db: &PgPool) -> Ready {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Invoicing)];
    let shop = shop_with(db, more, true).await;
    let methods = json!([
        {"provider": "test", "name": "Card"},
        {"provider": "test_hold", "name": "Held"},
        {"provider": "cash_on_delivery", "name": "Door"},
        {"provider": "bank_transfer", "name": "Transfer", "instructions": "IBAN"},
    ]);
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let book = shop.sold("BOOK", "10", json!({})).await;
    let product = shop
        .number(&format!(
            "SELECT product_id FROM catalog.variant WHERE id = {book}"
        ))
        .await;
    let class = json!({"class": "books", "products": [product.to_string()]});
    shop.run::<SetProductTaxClass>(class).await.unwrap();
    let permissions = [
        "invoicing.view",
        "invoicing.edit",
        "sales.cancel",
        "payment.refund",
    ];
    let staff = key(&shop, &permissions).await;
    Ready {
        shop,
        staff,
        shirt,
        book,
    }
}

fn seller(changes: Value) -> Value {
    let all = json!({
        "name": "Shirts Ltd", "street": "2 Port", "city": "Lyon", "postcode": "69001", "country": "FR",
        "tax_number": "FR1", "invoice_prefix": "INV-", "credit_prefix": "CN-",
    });
    with(all, changes)
}

impl Ready {
    async fn staff(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        let who = Some(("Authorization", &*self.staff));
        self.shop.request(who, method, address, None, &body).await
    }

    async fn set_seller(&self, market: i64, changes: Value) -> (u16, Value) {
        let address = format!("admin/invoicing/markets/{market}/seller");
        self.staff("PUT", &address, seller(changes)).await
    }

    /// Gives the ID and the number.
    async fn order(&self, guest: &str, lines: &[(&str, i64)], provider: &str) -> (i64, String) {
        for (variant, quantity) in lines {
            self.shop.put_in(guest, variant, *quantity).await;
        }
        self.shop.to_paris(guest).await;
        let totals = self.shop.read(guest).await;
        let total = totals["total"]["amount"].as_str().unwrap();
        let payment = json!({"payment": {"provider": provider, "token": "approve"}});
        let (status, answer) = place(&self.shop, guest, with(body(total), payment)).await;
        assert_eq!(status, 200, "{answer}");
        let text = |name: &str| answer[name].as_str().unwrap().to_owned();
        pay(&self.shop, guest, &text("number")).await;
        (text("id").parse().unwrap(), text("number"))
    }

    async fn refund(&self, order: i64, amount: &str) {
        let sql = format!("SELECT payment_id FROM sales.purchase WHERE id = {order}");
        let payment = self.shop.number(&sql).await.to_string();
        let refund = json!({"payment": payment, "amount": euro(amount)});
        self.shop.run::<NewRefund>(refund).await.unwrap();
    }

    async fn cancel(&self, order: i64) {
        let address = format!("admin/sales/orders/{order}/cancel");
        let answer = self
            .staff("POST", &address, json!({"reason": "other"}))
            .await;
        assert_eq!(answer.0, 200, "{}", answer.1);
    }

    async fn documents(&self, order: i64) -> Vec<Value> {
        let address = format!("admin/invoicing/orders/{order}/documents");
        let (status, answer) = self.staff("GET", &address, Value::Null).await;
        assert_eq!(status, 200, "{answer}");
        answer["documents"].as_array().unwrap().clone()
    }

    /// Such as `INV-1 65.00`.
    async fn short(&self, order: i64) -> Vec<String> {
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let all = self.documents(order).await;
        let short = all
            .iter()
            .map(|one| format!("{} {}", text(&one["number"]), text(&one["total"]["amount"])));
        short.collect()
    }

    async fn waiting(&self) -> Vec<String> {
        let address = "admin/invoicing/waiting-orders";
        let (_, answer) = self.staff("GET", address, Value::Null).await;
        let items = answer["items"].as_array().unwrap().iter();
        items
            .map(|one| one["id"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn catch_up(&self) {
        follow(&self.shop).await;
        work(&self.shop).await;
        follow(&self.shop).await;
    }
}

/// The net, the tax and the total of a rate.
fn rate(percent: &str, net: &str, tax: &str, gross: &str) -> Value {
    json!({"percent": percent, "net": euro(net), "tax": euro(tax), "gross": euro(gross)})
}

#[sqlx::test]
async fn an_invoice_shows_the_order(db: PgPool) {
    let own = ready(&db).await;
    assert_eq!(
        own.set_seller(1, json!({})).await,
        (200, json!({"version": "1"}))
    );
    own.shop.promotion("Sale", "10", &[], None).await;
    let (id, number) = own
        .order(ANNA, &[(&own.shirt, 2), (&own.book, 1)], "test")
        .await;
    own.catch_up().await;
    let all = own.documents(id).await;
    assert_eq!(all.len(), 1);
    let one = &all[0];
    for (field, expected) in [
        ("kind", json!("invoice")),
        ("number", json!("INV-1")),
        ("invoice", Value::Null),
        ("refund", Value::Null),
        ("order", json!(id.to_string())),
        ("order_number", json!(number)),
        ("prices_include_tax", json!(true)),
        ("goods", euro("70.00")),
        ("discount", euro("7.00")),
        ("shipping", euro("5.00")),
        ("shipping_name", json!("By standard")),
        // The shirts with the shipping, and the book.
        (
            "taxes",
            json!([
                rate("20", "49.17", "9.83", "59.00"),
                rate("5.5", "8.53", "0.47", "9.00")
            ]),
        ),
        ("net", euro("57.70")),
        ("tax", euro("10.30")),
        ("total", euro("68.00")),
        (
            "seller",
            json!({"name": "Shirts Ltd", "street": "2 Port", "city": "Lyon", "postcode": "69001",
            "country": "FR", "tax_number": "FR1"}),
        ),
    ] {
        assert_eq!(one[field], expected, "{field}");
    }
    assert_eq!(one["buyer"]["name"], "Ada Example");
    assert_eq!(one["buyer"]["country"], "FR");
    let lines: Vec<_> = one["lines"].as_array().unwrap().iter().collect();
    let short = |line: &Value| {
        json!([
            line["sku"],
            line["quantity"],
            line["total"],
            line["discount"],
            line["percent"]
        ])
    };
    assert_eq!(
        short(lines[0]),
        json!(["SHIRT", 2, euro("60.00"), euro("6.00"), "20"])
    );
    assert_eq!(
        short(lines[1]),
        json!(["BOOK", 1, euro("10.00"), euro("1.00"), "5.5"])
    );
}

#[sqlx::test]
async fn every_confirmed_order_has_the_next_number(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    let line = [(&*own.shirt, 1)];
    let mut confirmed = Vec::new();
    for provider in ["test", "test_hold", "cash_on_delivery"] {
        confirmed.push(own.order(ANNA, &line, provider).await.0);
    }
    let (pending, _) = own.order(BEN, &line, "bank_transfer").await;
    let (cancelled, _) = own.order(BEN, &line, "bank_transfer").await;
    own.cancel(cancelled).await;
    own.catch_up().await;
    for (place, id) in confirmed.iter().enumerate() {
        assert_eq!(own.short(*id).await, [format!("INV-{} 35.00", place + 1)]);
    }
    assert!(own.short(pending).await.is_empty());
    assert!(own.short(cancelled).await.is_empty());
    assert!(own.waiting().await.is_empty());
    let log = "SELECT concat_ws(' ', record_id, action) FROM kernel.change WHERE kind = 'invoicing.document' ORDER BY id";
    assert_eq!(
        own.shop.texts(log).await,
        ["1 created", "2 created", "3 created"]
    );
    // The newest first.
    let (_, list) = own
        .staff("GET", "admin/invoicing/documents", Value::Null)
        .await;
    assert_eq!(list["items"][0]["number"], "INV-3");
    // The follower builds everything again, and there is nothing new.
    sqlx::raw_sql("DELETE FROM kernel.reader")
        .execute(&db)
        .await
        .unwrap();
    own.catch_up().await;
    assert_eq!(
        own.shop
            .number("SELECT count(*) FROM invoicing.document")
            .await,
        3
    );
}

#[sqlx::test]
async fn nothing_changes_a_document(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    let (id, _) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
    own.catch_up().await;
    let before = own.documents(id).await;
    for sql in [
        "UPDATE invoicing.document SET market_id = 2",
        "DELETE FROM invoicing.document",
        "TRUNCATE invoicing.document",
        "TRUNCATE invoicing.series CASCADE",
    ] {
        let error = sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(&db)
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("never changes"),
            "{sql}: {error}"
        );
    }
    let others = json!({"version": "1", "name": "New Ltd", "invoice_prefix": "NEW-"});
    assert_eq!(own.set_seller(1, others).await.0, 200);
    let sql = "UPDATE sales.line SET name = 'Other'; UPDATE sales.purchase SET city = 'Rome'";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    own.catch_up().await;
    assert_eq!(own.documents(id).await, before);
    // Only new documents have the new seller, and a new prefix begins with 1.
    own.refund(id, "35.00").await;
    let (next, _) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
    own.catch_up().await;
    let credit = &own.documents(id).await[1];
    assert_eq!(
        json!([
            credit["number"],
            credit["invoice"],
            credit["seller"]["name"]
        ]),
        json!(["CN-1", "INV-1", "New Ltd"])
    );
    assert_eq!(own.short(next).await, ["NEW-1 35.00"]);
}

#[sqlx::test]
async fn refunds_and_the_rest(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    // EUR 35.00 with 20%, and EUR 10.00 with 5.5%.
    let (id, _) = own
        .order(ANNA, &[(&own.shirt, 1), (&own.book, 1)], "test")
        .await;
    own.catch_up().await;
    own.refund(id, "4.50").await;
    follow(&own.shop).await;
    assert_eq!(
        own.short(id).await,
        ["INV-1 45.00"],
        "the refund is not done yet"
    );
    own.catch_up().await;
    let all = own.documents(id).await;
    let credit = &all[1];
    assert_eq!(
        credit["taxes"],
        json!([
            rate("20", "2.92", "0.58", "3.50"),
            rate("5.5", "0.95", "0.05", "1.00")
        ])
    );
    let shown = json!([
        credit["kind"],
        credit["invoice"],
        credit["refund"],
        credit["net"],
        credit["tax"],
        credit["lines"]
    ]);
    assert_eq!(
        shown,
        json!(["credit_note", "INV-1", "1", euro("3.87"), euro("0.63"), []])
    );
    own.refund(id, "0.01").await;
    own.refund(id, "7.77").await;
    own.catch_up().await;
    own.cancel(id).await;
    own.catch_up().await;
    // The refund of the rest does not make one more.
    let expected = [
        "INV-1 45.00",
        "CN-1 4.50",
        "CN-2 0.01",
        "CN-3 7.77",
        "CN-4 32.72",
    ];
    assert_eq!(own.short(id).await, expected);
    assert_eq!(own.documents(id).await[4]["refund"], Value::Null);
    adds_up(&own.shop).await;
    let last = "SELECT count(*) FROM payment.move WHERE kind = 'refund' AND state = 'done'";
    assert_eq!(own.shop.number(last).await, 4);
}

/// Of every order that is taken back, each rate adds up to the invoice.
async fn adds_up(shop: &Shop) {
    let sql = "SELECT count(*) FROM (
             SELECT d.order_id FROM invoicing.document d, jsonb_array_elements(d.content -> 'taxes') r
             WHERE d.order_id IN (SELECT id FROM sales.purchase WHERE state = 'cancelled')
             GROUP BY d.order_id, r ->> 'percent'
             HAVING sum(CASE d.kind WHEN 'invoice' THEN 1 ELSE -1 END * (r #>> '{net,amount}')::numeric) <> 0
                 OR sum(CASE d.kind WHEN 'invoice' THEN 1 ELSE -1 END * (r #>> '{tax,amount}')::numeric) <> 0
         ) wrong";
    assert_eq!(shop.number(sql).await, 0);
}

#[sqlx::test]
async fn cancelled_without_money(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    let gift = own
        .shop
        .sold("GIFT", "0", json!({"delivery": "gift_card"}))
        .await;
    own.shop.put_in(BEN, &gift, 1).await;
    own.shop
        .choose(BEN, "address", json!({"country": "FR"}))
        .await;
    let free = with(body("0.00"), json!({"payment": null}));
    let (status, answer) = place(&own.shop, BEN, free).await;
    assert_eq!(status, 200, "{answer}");
    let free = answer["id"].as_str().unwrap().parse().unwrap();
    let mut orders = Vec::new();
    for provider in ["cash_on_delivery", "test_hold"] {
        orders.push(own.order(ANNA, &[(&own.shirt, 1)], provider).await.0);
    }
    own.catch_up().await;
    own.cancel(free).await;
    for id in &orders {
        own.cancel(*id).await;
    }
    own.catch_up().await;
    assert_eq!(own.short(free).await, ["INV-1 0.00"]);
    assert_eq!(own.short(orders[0]).await, ["INV-2 35.00", "CN-1 35.00"]);
    assert_eq!(own.short(orders[1]).await, ["INV-3 35.00", "CN-2 35.00"]);
    adds_up(&own.shop).await;
}

#[sqlx::test]
async fn orders_wait_for_the_seller(db: PgPool) {
    let own = ready(&db).await;
    let line = [(&*own.shirt, 1)];
    let (first, _) = own.order(ANNA, &line, "test").await;
    let (second, _) = own.order(BEN, &line, "cash_on_delivery").await;
    let (gone, _) = own.order(ANNA, &line, "test").await;
    own.catch_up().await;
    assert_eq!(
        own.waiting().await,
        [first, second, gone].map(|id| id.to_string())
    );
    own.refund(first, "5.00").await;
    own.cancel(gone).await;
    own.catch_up().await;
    assert_eq!(
        own.waiting().await,
        [first, second].map(|id| id.to_string())
    );
    assert_eq!(
        own.staff("GET", "admin/invoicing/markets/1/seller", Value::Null)
            .await
            .0,
        404
    );
    own.set_seller(1, json!({})).await;
    // Without the change log, only the job can do it.
    work(&own.shop).await;
    assert!(own.waiting().await.is_empty());
    assert_eq!(own.short(first).await, ["INV-1 35.00", "CN-1 5.00"]);
    assert_eq!(own.short(second).await, ["INV-2 35.00"]);
    own.catch_up().await;
    assert!(own.short(gone).await.is_empty());
}

/// The shop was open before it had invoices, and changes were missed.
#[sqlx::test]
async fn a_new_start(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    let line = [(&*own.shirt, 1)];
    let (first, _) = own.order(ANNA, &line, "test").await;
    own.catch_up().await;
    let (second, _) = own.order(ANNA, &line, "test").await;
    own.cancel(first).await;
    let sql = "DELETE FROM kernel.change; DELETE FROM kernel.reader";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    follow(&own.shop).await;
    assert_eq!(own.short(first).await, ["INV-1 35.00", "CN-1 35.00"]);
    assert_eq!(own.short(second).await, ["INV-2 35.00"]);
}

#[sqlx::test]
async fn the_seller(db: PgPool) {
    let own = ready(&db).await;
    for (change, expected) in [
        (json!({"name": " "}), "name invalid"),
        (json!({"city": "a\nb"}), "city invalid"),
        (json!({"tax_number": "x".repeat(201)}), "tax_number invalid"),
        (json!({"country": "XX"}), "country unknown"),
        (json!({"invoice_prefix": "A1"}), "invoice_prefix invalid"),
        (json!({"credit_prefix": ""}), "credit_prefix invalid"),
        (
            json!({"credit_prefix": "x".repeat(21)}),
            "credit_prefix invalid",
        ),
        (json!({"credit_prefix": "A B"}), "credit_prefix invalid"),
    ] {
        let (status, answer) = own.set_seller(1, change).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
    assert_eq!(own.set_seller(9, json!({})).await.0, 404);
    assert_eq!(own.set_seller(1, json!({"version": "1"})).await.0, 404);
    // Nobody has a number yet, so a mistake can be corrected.
    assert_eq!(
        own.set_seller(1, json!({"tax_number": "typo"})).await.0,
        200
    );
    assert_eq!(own.set_seller(1, json!({})).await.0, 409);
    assert_eq!(
        own.set_seller(1, json!({"version": "1"})).await,
        (200, json!({"version": "2"}))
    );
    assert_eq!(
        own.set_seller(1, json!({"version": "2"})).await,
        (200, json!({"version": "2"}))
    );
    assert_eq!(own.set_seller(1, json!({"version": "1"})).await.0, 409);
    let (_, read) = own
        .staff("GET", "admin/invoicing/markets/1/seller", Value::Null)
        .await;
    assert_eq!(
        read,
        with(seller(json!({})), json!({"market": "1", "version": "2"}))
    );

    // Another company, before and after the first number.
    let taken = ["invoice_prefix taken", "credit_prefix taken"];
    for _ in 0..2 {
        let (status, answer) = own.set_seller(2, json!({"tax_number": "JP1"})).await;
        assert_eq!(status, 422);
        assert_eq!(mistakes(&answer), taken);
        own.order(ANNA, &[(&own.shirt, 1)], "test").await;
        own.catch_up().await;
    }
    let (status, answer) = own
        .set_seller(
            1,
            json!({"version": "2", "tax_number": "FR2", "credit_prefix": "C-"}),
        )
        .await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec![taken[0].to_owned()])
    );
    // The same company.
    assert_eq!(own.set_seller(2, json!({})).await.0, 200);
    let log = "SELECT concat_ws(' ', record_id, action) FROM kernel.change WHERE kind = 'invoicing.seller' ORDER BY id";
    assert_eq!(
        own.shop.texts(log).await,
        ["1 created", "1 edited", "2 created"]
    );
}

/// Two markets with one prefix have one row of numbers.
#[sqlx::test]
async fn markets_share_a_prefix(db: PgPool) {
    let own = ready(&db).await;
    for market in [1, 2] {
        assert_eq!(
            own.set_seller(market, json!({"credit_prefix": "INV-"}))
                .await
                .0,
            200
        );
    }
    let mut orders = Vec::new();
    for _ in 0..3 {
        orders.push(own.order(ANNA, &[(&own.shirt, 1)], "test").await.0);
    }
    let sql = format!(
        "UPDATE sales.purchase SET market_id = 2 WHERE id = {}",
        orders[1]
    );
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(&db)
        .await
        .unwrap();
    own.catch_up().await;
    own.cancel(orders[0]).await;
    own.catch_up().await;
    assert_eq!(own.short(orders[1]).await, ["INV-2 35.00"]);
    assert_eq!(own.short(orders[0]).await, ["INV-1 35.00", "INV-4 35.00"]);
}

#[sqlx::test]
async fn who_sees_documents(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    let (id, number) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
    own.catch_up().await;
    let address = format!("invoicing/my-orders/{number}/documents");
    let (status, answer) = own.shop.send(ANNA, "GET", &address, Value::Null).await;
    let one = &answer["documents"][0];
    assert_eq!((status, &one["number"]), (200, &json!("INV-1")));
    for hidden in ["id", "order", "market", "refund"] {
        assert!(one.get(hidden).is_none(), "{hidden}");
    }
    let (status, others) = own.shop.send(BEN, "GET", &address, Value::Null).await;
    let nobodys = "invoicing/my-orders/K7M-2QX-94T/documents";
    let (same, nobodys) = own.shop.send(BEN, "GET", nobodys, Value::Null).await;
    assert_eq!(
        (status, same, &others["detail"]),
        (404, 404, &nobodys["detail"])
    );
    assert_eq!(
        own.staff("GET", "admin/invoicing/orders/99/documents", Value::Null)
            .await
            .0,
        404
    );
    for address in [
        "admin/invoicing/documents".to_owned(),
        "admin/invoicing/waiting-orders".to_owned(),
        "admin/invoicing/markets/1/seller".to_owned(),
        format!("admin/invoicing/orders/{id}/documents"),
    ] {
        let (status, _) = own.shop.send(ANNA, "GET", &address, Value::Null).await;
        assert!(matches!(status, 401 | 403), "{address}: {status}");
    }
}

#[sqlx::test]
async fn only_some_staff_set_the_seller(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Invoicing)];
    let shop = shop_with(&db, more, true).await;
    let viewer = key(&shop, &["invoicing.view", "sales.view"]).await;
    let who = Some(("Authorization", &*viewer));
    let address = "admin/invoicing/markets/1/seller";
    let answer = shop
        .request(who, "PUT", address, None, &seller(json!({})))
        .await;
    assert_eq!(answer.0, 403);
}

/// SC-002
#[sqlx::test]
async fn twenty_write_at_once(db: PgPool) {
    let own = Arc::new(ready(&db).await);
    for _ in 0..5 {
        let (id, _) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
        own.refund(id, "1.00").await;
    }
    follow(&own.shop).await;
    assert_eq!(own.waiting().await.len(), 5);
    work(&own.shop).await;
    own.set_seller(1, json!({})).await;
    // Twenty workers do the same job. None of them fails, because they wait for each other.
    let copy = "INSERT INTO kernel.job (kind, input)
         SELECT kind, input FROM kernel.job, generate_series(1, 19) WHERE kind = 'invoicing.write_waiting'";
    sqlx::raw_sql(copy).execute(&db).await.unwrap();
    let all = (0..20).map(|_| {
        let worker = Worker::new(own.shop.database.clone(), &own.shop.registry);
        tokio::spawn(async move { worker.run_waiting_jobs().await })
    });
    for one in all.collect::<Vec<_>>() {
        one.await.unwrap();
    }
    let numbers =
        "SELECT string_agg(prefix || place, ' ' ORDER BY prefix, place) FROM invoicing.document";
    let expected = "CN-1 CN-2 CN-3 CN-4 CN-5 INV-1 INV-2 INV-3 INV-4 INV-5";
    assert_eq!(own.shop.texts(numbers).await, [expected]);
    let failed = "SELECT count(*) FROM kernel.job WHERE kind = 'invoicing.write_waiting'";
    assert_eq!(own.shop.number(failed).await, 0);
}

/// The seller is set while the worker sees that there is none.
#[sqlx::test]
async fn no_order_is_forgotten(db: PgPool) {
    let own = Arc::new(ready(&db).await);
    follow(&own.shop).await;
    let (id, _) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
    // What the worker does for this order.
    let mut worker = db.begin().await.unwrap();
    let sql = format!(
        "LOCK TABLE invoicing.series IN EXCLUSIVE MODE; INSERT INTO invoicing.waiting VALUES ({id}, 1);
         DELETE FROM kernel.change"
    );
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(&mut *worker)
        .await
        .unwrap();
    let staff = Arc::clone(&own);
    let set = tokio::spawn(async move { staff.set_seller(1, json!({})).await.0 });
    let locks = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'
         AND query LIKE 'LOCK TABLE%'";
    while own.shop.number(locks).await == 0 {
        assert!(
            !set.is_finished(),
            "the seller does not wait for the worker"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    worker.commit().await.unwrap();
    assert_eq!(set.await.unwrap(), 200);
    work(&own.shop).await;
    assert_eq!(own.short(id).await, ["INV-1 35.00"]);
}

/// The worker comes only after the order is cancelled.
#[sqlx::test]
async fn cancelled_before_the_worker_comes(db: PgPool) {
    let own = ready(&db).await;
    own.set_seller(1, json!({})).await;
    follow(&own.shop).await;
    let (id, _) = own.order(ANNA, &[(&own.shirt, 1)], "test").await;
    own.cancel(id).await;
    own.catch_up().await;
    assert!(own.short(id).await.is_empty());
}
