//! What an order and its documents keep when the customer, the product or the time zone changes (spec 090), and when the account is
//! deleted (spec 088). With all modules that know customers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use axum::body::Body;
use axum::http::Request;
use catalog::api::{EditChannel, EditMarket, EditProduct};
use download::Downloads;
use ecomminux_kernel::Module;
use ecomminux_kernel::api::{Time, TimeZone};
use fulfilment::Fulfilment;
use invoicing::Invoicing;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, ORDERS, Shop, body, follow, key, pay, placed, shop_with, with};
use tower::ServiceExt;

const EMAIL: &str = "eva.marker@example.com";
const NAME: &str = "Eva Marker";

/// Everything that the shop must keep for ever.
const DOCUMENTS: [&str; 8] = [
    "sales.purchase",
    "sales.line",
    "sales.calculation",
    "payment.payment",
    "invoicing.document",
    "fulfilment.parcel",
    "fulfilment.parcel_line",
    "download.start",
];

/// Without a retry key, because these requests do not take one.
async fn send(shop: &Shop, who: (&str, &str), method: &str, address: &str, body: Value) -> Value {
    let request = Request::builder().method(method);
    let request = request.uri(format!("/v1/{address}")).header(who.0, who.1);
    let request = request.header("Content-Type", "application/json");
    let request = request.body(Body::from(body.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let status = answer.status();
    let answer = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&answer.unwrap()).unwrap();
    assert_eq!(status, 200, "{address}: {answer}");
    answer
}

async fn dump(shop: &Shop) -> Vec<String> {
    let mut all = Vec::new();
    for table in DOCUMENTS {
        let sql = format!(
            "SELECT coalesce(string_agg(t::text, E'\\n' ORDER BY t::text), '') FROM {table} t"
        );
        all.extend(shop.texts(&sql).await);
    }
    all
}

/// The tables with a row that has one of these texts.
async fn tables_with(shop: &Shop, texts: &[&str]) -> Vec<String> {
    let sql = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema') ORDER BY 1";
    let mut found = Vec::new();
    for table in shop.texts(sql).await {
        let sql = format!("SELECT count(*) FROM {table} t WHERE t::text ILIKE ANY ($1)");
        let texts: Vec<_> = texts.iter().map(|text| format!("%{text}%")).collect();
        let count = sqlx::query_scalar::<_, i64>(AssertSqlSafe(sql)).bind(texts);
        if count.fetch_one(&shop.db).await.unwrap() > 0 {
            found.push(table);
        }
    }
    found
}

/// A shop where Ben has ordered as a guest, and Eva, who is signed in, has two orders. The first one has an invoice, a parcel and a download.
async fn ready(db: &PgPool) -> (Shop, String, String) {
    let more: Vec<Box<dyn Module>> = vec![
        Box::new(Fulfilment),
        Box::new(Invoicing),
        Box::new(Downloads),
    ];
    let shop = shop_with(db, more, true).await;
    set_zones(&shop, "Europe/Paris", "Asia/Tokyo").await;
    let mug = shop.sold("MUG", "30", Value::Null).await;
    let seller = json!({"market": "1", "name": "Shirts Ltd", "street": "2 Port", "city": "Lyon", "postcode": "69001",
        "country": "FR", "tax_number": "FR1", "invoice_prefix": "INV-", "credit_prefix": "CN-"});
    shop.run::<invoicing::api::SetSeller>(seller).await.unwrap();
    shop.put_in(BEN, &mug, 1).await;
    shop.to_paris(BEN).await;
    let number = placed(&shop, BEN, "35.00").await;
    pay(&shop, BEN, &number).await;

    let new = json!({"name": NAME, "email": EMAIL, "password": "correct horse"});
    let answer = send(&shop, ("Visitor", ANNA), "POST", "customer/accounts", new).await;
    let eva = format!("Bearer {}", answer["session"].as_str().unwrap());
    let who = Some(("Authorization", &*eva));
    let ask = async |method: &str, address: &str, body: Value| {
        let (status, answer) = shop.request(who, method, address, None, &body).await;
        assert_eq!(status, 200, "{address}: {answer}");
        answer
    };
    let own = json!({"name": NAME, "street": "1 Road", "city": "Paris", "country": "FR"});
    ask("POST", "customer/addresses", json!({"address": own})).await;
    let line = json!({"variant": mug, "quantity": 1});
    let mut numbers = Vec::new();
    for _ in 0..2 {
        ask("POST", "cart/channels/eu_web/lines", line.clone()).await;
        ask(
            "PUT",
            "checkout/channels/eu_web/address",
            json!({"country": "FR", "postcode": "75099"}),
        )
        .await;
        let method = json!({"method": "standard"});
        ask("PUT", "checkout/channels/eu_web/shipping_method", method).await;
        let order = with(body("35.00"), json!({"email": EMAIL, "name": NAME}));
        let order = ask("POST", ORDERS, order).await;
        numbers.push(order["number"].as_str().unwrap().to_owned());
    }
    // Something is still in the cart and the checkout.
    ask("POST", "cart/channels/eu_web/lines", line).await;
    ask(
        "PUT",
        "checkout/channels/eu_web/address",
        json!({"country": "FR"}),
    )
    .await;
    let first = format!("sales/my-orders/{}/payment", numbers[0]);
    ask("POST", &first, json!({})).await;
    follow(&shop).await;

    let permissions = ["fulfilment.send", "sales.view", "customer.delete"];
    let staff = key(&shop, &permissions).await;
    let parcel =
        json!({"location": "1", "lines": [{"variant": mug, "quantity": 1}], "carrier": "DHL"});
    let sent = shop.request(
        Some(("Authorization", &staff)),
        "POST",
        "admin/fulfilment/orders/2/parcels",
        None,
        &parcel,
    );
    let (status, answer) = sent.await;
    assert_eq!(status, 200, "{answer}");
    let start = "INSERT INTO download.start (order_id, file_id, owner, open_until) VALUES (2, 7, 'customer 1', now())";
    sqlx::raw_sql(start).execute(db).await.unwrap();
    (shop, eva, staff)
}

async fn set_zones(shop: &Shop, market: &str, channel: &str) {
    let version = async |table: &str| {
        let sql = format!("SELECT version::text FROM catalog.{table} WHERE id = 1");
        shop.texts(&sql).await.remove(0)
    };
    let edit = json!({"id": "1", "version": version("market").await, "time_zone": market});
    shop.run::<EditMarket>(edit).await.unwrap();
    let edit =
        json!({"channel": "eu_web", "version": version("channel").await, "time_zone": channel});
    shop.run::<EditChannel>(edit).await.unwrap();
}

/// Everything that the shop has about Eva.
async fn export(shop: &Shop, eva: &str) -> Value {
    let who = Some(("Authorization", eva));
    let (status, data) = shop
        .request(who, "GET", "customer/me/data", None, &Value::Null)
        .await;
    assert_eq!(status, 200, "{data}");
    data
}

const PARTS: [&str; 4] = [
    "orders",
    "invoices_and_credit_notes",
    "parcels",
    "downloads",
];

fn check_times(one: &Value, zone: &str, names: &[&str]) {
    assert_eq!(one["time_zone"], zone, "{one}");
    let zone = TimeZone::find(zone).unwrap();
    for name in names {
        let time: Time = serde_json::from_value(one[name].clone()).unwrap();
        let shown = &one[format!("{name}_local")];
        assert_eq!(shown, time.local(&zone).as_str(), "{name}");
    }
}

/// The buyer sees the same as on the day of the order.
#[sqlx::test]
async fn later_changes_do_not_touch_a_document(db: PgPool) {
    let (shop, eva, _) = ready(&db).await;
    let before = export(&shop, &eva).await;
    let order = &before["orders"][0];
    assert_eq!(order["lines"][0]["name"], "MUG");

    let version = shop.texts("SELECT version::text FROM catalog.product WHERE id = 1");
    let variant = &order["lines"][0]["variant"];
    let edit = json!({"id": "1", "version": version.await[0], "name": "Cup", "variants": [{"id": variant, "sku": "CUP"}]});
    shop.run::<EditProduct>(edit).await.unwrap();
    let names = "SELECT concat_ws(' ', p.name, v.sku) FROM catalog.product p JOIN catalog.variant v ON v.product_id = p.id";
    assert_eq!(shop.texts(names).await, ["Cup CUP"]);
    shop.price(variant.as_str().unwrap(), "99", json!("1"))
        .await;
    let who = Some(("Authorization", &*eva));
    let new = json!({"name": "Eva Other"});
    let renamed = shop.request(who, "PUT", "customer/me", None, &new).await;
    assert_eq!(renamed.0, 200, "{}", renamed.1);
    // As after the link in the email.
    let email = "UPDATE customer.account SET email = 'other@example.com'";
    sqlx::raw_sql(email).execute(&db).await.unwrap();
    let own = json!({"address": {"name": "Eva Other", "street": "9 New", "city": "Nice", "country": "FR"}, "version": "1"});
    let moved = shop
        .request(who, "PUT", "customer/addresses/1", None, &own)
        .await;
    assert_eq!(moved.0, 200, "{}", moved.1);
    set_zones(&shop, "Asia/Kolkata", "America/New_York").await;
    follow(&shop).await;

    let after = export(&shop, &eva).await;
    assert_eq!(after["account"]["name"], "Eva Other");
    for part in PARTS {
        assert_ne!(before[part], json!([]), "{part}");
        assert_eq!(after[part], before[part], "{part}");
    }
}

#[sqlx::test]
async fn times_are_those_of_the_channel_and_the_market(db: PgPool) {
    let (shop, eva, staff) = ready(&db).await;
    // In Tokyo it is the next day, and in Paris it is not.
    let sql = "UPDATE sales.purchase SET created_at = '2026-12-30 15:30Z' WHERE id = 2;
         -- As before this version.
         UPDATE sales.purchase SET time_zone = NULL WHERE id = 3;
         INSERT INTO invoicing.document (kind, prefix, place, order_id, invoice_id, refund_id, market_id, content)
         SELECT 'credit_note', 'CN-', 1, order_id, id, 99, market_id, content - 'time_zone' FROM invoicing.document
         WHERE order_id = 2";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    set_zones(&shop, "Asia/Kolkata", "America/New_York").await;

    let data = export(&shop, &eva).await;
    let [first, second] = [0, 1].map(|place| &data["orders"][place]);
    assert_eq!(first["created_at_local"], "2026-12-31T00:30:00+09:00");
    check_times(first, "Asia/Tokyo", &["created_at", "finished_at"]);
    check_times(second, "America/New_York", &["created_at"]);
    let paid = &first["payment_details"];
    check_times(paid, "Asia/Tokyo", &["created_at", "changed_at"]);
    check_times(&data["parcels"][0], "Asia/Tokyo", &["sent_at"]);
    check_times(&data["downloads"][0], "Asia/Tokyo", &["at"]);
    let documents = &data["invoices_and_credit_notes"];
    check_times(&documents[0], "Europe/Paris", &["issued_at"]);
    check_times(&documents[1], "UTC", &["issued_at"]);

    // Staff see the same as the buyer.
    let staff = Some(("Authorization", &*staff));
    let ask = async |address: &str| {
        let (status, answer) = shop
            .request(staff, "GET", address, None, &Value::Null)
            .await;
        assert_eq!(status, 200, "{address}: {answer}");
        answer
    };
    let order = ask("admin/sales/orders/2").await;
    for name in ["created_at_local", "finished_at_local", "time_zone"] {
        assert_eq!(order[name], first[name]);
    }
    let password = json!({"password": "correct horse"});
    send(
        &shop,
        ("Authorization", &eva),
        "DELETE",
        "customer/me",
        password,
    )
    .await;
    let list = ask("admin/sales/orders-of-deleted-customers").await;
    let names = ["ordered_at", "deleted_at"];
    check_times(&list["items"][0], "Asia/Tokyo", &names);
    check_times(&list["items"][1], "America/New_York", &names);
}

#[sqlx::test]
async fn documents_stay_and_everything_else_goes(db: PgPool) {
    let (shop, eva, staff) = ready(&db).await;
    let who = ("Authorization", &*eva);
    let before = dump(&shop).await;
    assert!(before.iter().all(|table| !table.is_empty()), "{before:?}");

    // The export has every part, and nothing of Ben.
    let (_, data) = shop
        .request(Some(who), "GET", "customer/me/data", None, &Value::Null)
        .await;
    let count = |part: &str| data[part].as_array().map(Vec::len);
    let parts = [
        "addresses",
        "orders",
        "invoices_and_credit_notes",
        "parcels",
        "downloads",
        "cart_lines",
        "checkout_choices",
    ];
    assert_eq!(parts.map(count), [1, 2, 1, 1, 1, 1, 1].map(Some), "{data}");
    assert_eq!(data["account"]["email"], EMAIL);
    let order = &data["orders"][0];
    assert_eq!(
        (&order["address"]["name"], &order["lines"][0]["sku"]),
        (&json!(NAME), &json!("MUG"))
    );
    assert_eq!(order["payment_details"]["provider"], "test");
    assert_eq!(data["invoices_and_credit_notes"][0]["buyer"]["name"], NAME);
    for part in ["parcels", "downloads"] {
        assert_eq!(data[part][0]["order_number"], order["number"]);
    }
    assert!(
        !data.to_string().contains("ada@example.com"),
        "the address of Ben"
    );

    let password = json!({"password": "correct horse"});
    send(&shop, who, "DELETE", "customer/me", password).await;
    assert_eq!(dump(&shop).await, before, "a document has changed");
    // Every table of the database was searched.
    let kept = ["invoicing.document", "sales.purchase"];
    assert_eq!(tables_with(&shop, &[EMAIL, NAME]).await, kept);

    // Staff find both orders, and not the one of the guest.
    let staff = Some(("Authorization", &*staff));
    let address = "admin/sales/orders-of-deleted-customers";
    let (status, list) = shop
        .request(staff, "GET", address, None, &Value::Null)
        .await;
    assert_eq!(status, 200, "{list}");
    let items = list["items"].as_array().unwrap();
    let short = items
        .iter()
        .map(|one| json!([one["order"], one["customer"]]));
    assert_eq!(Value::from_iter(short), json!([["2", "1"], ["3", "1"]]));
    let same = "SELECT count(*) FROM sales.deleted_customer_order d JOIN sales.purchase p
         ON p.id = d.purchase_id AND p.created_at = d.ordered_at AND p.guest = 0 AND d.deleted_at > p.created_at";
    assert_eq!(shop.number(same).await, 2);
    let (_, order) = shop
        .request(staff, "GET", "admin/sales/orders/2", None, &Value::Null)
        .await;
    assert_eq!(
        (&order["guest"], &order["email"]),
        (&json!(0), &json!(EMAIL))
    );
    let guest = Some(("Visitor", ANNA));
    assert_eq!(
        shop.request(guest, "GET", address, None, &Value::Null)
            .await
            .0,
        401
    );
}

/// The list of the orders and the deletion are one step.
#[sqlx::test]
async fn nothing_is_deleted_without_the_list(db: PgPool) {
    let (shop, eva, staff) = ready(&db).await;
    let wrong = "ALTER TABLE sales.deleted_customer_order ADD CHECK (purchase_id <> 3)";
    sqlx::raw_sql(wrong).execute(&db).await.unwrap();
    let staff = Some(("Authorization", &*staff));
    let one = "admin/customer/accounts/1";
    assert_eq!(
        shop.request(staff, "DELETE", one, None, &json!({})).await.0,
        500
    );
    let who = Some(("Authorization", &*eva));
    let (status, data) = shop
        .request(who, "GET", "customer/me/data", None, &Value::Null)
        .await;
    assert_eq!(
        (status, data["cart_lines"].as_array().unwrap().len()),
        (200, 1)
    );
    let listed = "SELECT count(*) FROM sales.deleted_customer_order";
    assert_eq!(shop.number(listed).await, 0);
}

async fn clean(shop: &Shop, staff: &str, years: u32, orders: u32) -> (u16, Value) {
    let address = "admin/sales/orders-of-deleted-customers/clean";
    let body = json!({"years": years, "orders": orders});
    let who = Some(("Authorization", staff));
    shop.request(who, "POST", address, None, &body).await
}

/// How many can be cleaned, and how many are still needed.
async fn preview(shop: &Shop, staff: &str, years: u32) -> [u64; 2] {
    let address = format!("admin/sales/orders-of-deleted-customers/old?years={years}");
    let who = Some(("Authorization", staff));
    let (status, answer) = shop.request(who, "GET", &address, None, &Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    assert!(
        answer["note"]
            .as_str()
            .is_some_and(|note| note.contains("Invoices")),
        "{answer}"
    );
    ["orders", "needed"].map(|name| answer[name].as_u64().unwrap())
}

/// Eva is gone, and all orders are from eleven years ago.
async fn long_ago(db: &PgPool) -> (Shop, String) {
    let (shop, eva, _) = ready(db).await;
    let password = json!({"password": "correct horse"});
    let who = ("Authorization", &*eva);
    send(&shop, who, "DELETE", "customer/me", password).await;
    let ago = "UPDATE sales.purchase SET created_at = created_at - interval '11 years', finished_at = finished_at - interval '2 days';
        UPDATE sales.deleted_customer_order SET ordered_at = ordered_at - interval '11 years'";
    sqlx::raw_sql(ago).execute(db).await.unwrap();
    let staff = ["sales.clean", "sales.view", "sales.cancel"];
    let staff = key(&shop, &staff).await;
    (shop, staff)
}

#[sqlx::test]
async fn old_orders_are_cleaned(db: PgPool) {
    let (shop, staff) = long_ago(&db).await;
    let who = Some(("Authorization", &*staff));
    let order = async || {
        let address = "admin/sales/orders/2";
        shop.request(who, "GET", address, None, &Value::Null)
            .await
            .1
    };
    let (before, documents) = (order().await, dump(&shop).await);
    // The second order of Eva is pending. The one of the guest Ben is never counted.
    assert_eq!(preview(&shop, &staff, 10).await, [1, 1]);
    assert_eq!(preview(&shop, &staff, 12).await, [0, 0]);
    for (years, orders, code) in [(0, 1, "years"), (101, 1, "years"), (10, 2, "orders")] {
        let (status, answer) = clean(&shop, &staff, years, orders).await;
        assert_eq!(status, 422, "{answer}");
        assert!(answer.to_string().contains(code), "{answer}");
    }
    let viewer = key(&shop, &["sales.view", "sales.edit", "sales.cancel"]).await;
    assert_eq!(clean(&shop, &viewer, 10, 1).await.0, 403);
    assert_eq!(dump(&shop).await, documents, "nothing has changed yet");

    let done = json!({"cleaned": 1, "left": 0});
    assert_eq!(clean(&shop, &staff, 10, 1).await, (200, done));
    assert_eq!(preview(&shop, &staff, 10).await, [0, 1]);
    let mut expected = before;
    expected["email"] = json!("");
    expected["address"] = json!({"name": "", "company": null, "street": "", "city": "", "region": null, "postcode": null,
        "country": "FR", "phone": null});
    assert_eq!(order().await, expected, "the amounts and the goods stay");
    let after = dump(&shop).await;
    for (place, table) in DOCUMENTS.iter().enumerate() {
        let is_cleaned = ["sales.purchase", "sales.calculation"].contains(table);
        assert_eq!(after[place] != documents[place], is_cleaned, "{table}");
    }
    let ben = "SELECT count(*) FROM sales.purchase WHERE id = 1 AND name <> '' AND street <> ''";
    assert_eq!(shop.number(ben).await, 1);
    let list = "admin/sales/orders-of-deleted-customers";
    let (_, list) = shop.request(who, "GET", list, None, &Value::Null).await;
    check_times(&list["items"][0], "Asia/Tokyo", &["cleaned_at"]);
    assert_eq!(list["items"][1]["cleaned_at"], Value::Null);

    // When the last one is finished too, only the invoice has the customer.
    let reason = json!({"reason": "other"});
    let cancel = "admin/sales/orders/3/cancel";
    assert_eq!(
        shop.request(who, "POST", cancel, None, &reason).await.0,
        200
    );
    // Other modules may not know it yet.
    assert_eq!(preview(&shop, &staff, 10).await, [0, 1]);
    let yesterday = "UPDATE sales.purchase SET finished_at = finished_at - interval '1 day'";
    sqlx::raw_sql(yesterday).execute(&db).await.unwrap();
    let done = json!({"cleaned": 1, "left": 0});
    assert_eq!(clean(&shop, &staff, 10, 1).await, (200, done));
    let left = tables_with(&shop, &[EMAIL, NAME, "75099"]).await;
    assert_eq!(left, ["invoicing.document"]);
}

/// The shop still has to send something or to write an invoice.
#[sqlx::test]
async fn an_order_that_is_needed_stays(db: PgPool) {
    let (shop, staff) = long_ago(&db).await;
    for (add, remove) in [
        (
            "INSERT INTO fulfilment.open_order VALUES (2)",
            "DELETE FROM fulfilment.open_order WHERE order_id = 2",
        ),
        (
            "INSERT INTO invoicing.waiting VALUES (2, 1)",
            "DELETE FROM invoicing.waiting",
        ),
    ] {
        sqlx::raw_sql(add).execute(&db).await.unwrap();
        assert_eq!(preview(&shop, &staff, 10).await, [0, 2], "{add}");
        assert_eq!(clean(&shop, &staff, 10, 1).await.0, 422, "{add}");
        sqlx::raw_sql(remove).execute(&db).await.unwrap();
    }
    assert_eq!(preview(&shop, &staff, 10).await, [1, 1]);
}

/// The law wants the same buyer as on the invoice.
#[sqlx::test]
async fn a_credit_note_after_the_cleaning(db: PgPool) {
    let (shop, staff) = long_ago(&db).await;
    let done = json!({"cleaned": 1, "left": 0});
    assert_eq!(clean(&shop, &staff, 10, 1).await, (200, done));
    let payment = shop.texts("SELECT payment_id::text FROM sales.purchase WHERE id = 2");
    let refund = json!({"payment": payment.await[0], "amount": support::euro("5")});
    shop.run::<payment::api::NewRefund>(refund).await.unwrap();
    support::work(&shop).await;
    follow(&shop).await;
    let buyers = "SELECT concat_ws(' ', kind, content -> 'buyer' ->> 'name') FROM invoicing.document WHERE order_id = 2 ORDER BY id";
    let expected = ["invoice Eva Marker", "credit_note Eva Marker"];
    assert_eq!(shop.texts(buyers).await, expected);
}

#[sqlx::test]
async fn many_orders_go_in_parts(db: PgPool) {
    let (shop, staff) = long_ago(&db).await;
    // No real number has an A, because numbers have no vowels.
    let copy = "INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
             prices_include_tax, email, name, street, city, country, discounts, taxes, state, created_at, finished_at)
         SELECT 'A' || n, 'customer 1', 1, 1, 'EUR', 0, 0, 0, 0, true, 'a', 'b', 'c', 'd', 'FR', '[]', '[]', 'confirmed',
             now() - interval '20 years', now() - interval '20 years' FROM generate_series(1, 250) AS n;
         INSERT INTO sales.deleted_customer_order (purchase_id, customer_id, ordered_at)
         SELECT id, 1, created_at FROM sales.purchase WHERE number LIKE 'A%'";
    sqlx::raw_sql(copy).execute(&db).await.unwrap();
    assert_eq!(preview(&shop, &staff, 15).await, [250, 0]);
    // Two at the same moment do not do the same work.
    let (one, two) = tokio::join!(clean(&shop, &staff, 15, 250), clean(&shop, &staff, 15, 250));
    let mut both = [one.0, two.0];
    both.sort_unstable();
    assert_eq!(both, [200, 422]);
    let done = json!({"cleaned": 50, "left": 0});
    assert_eq!(clean(&shop, &staff, 15, 50).await, (200, done));
    let left = "SELECT count(*) FROM sales.purchase WHERE number LIKE 'A%' AND name <> ''";
    assert_eq!(shop.number(left).await, 0);
    let log = "SELECT count(*) FROM kernel.change WHERE kind = 'sales.deleted_customer_order' AND action = 'cleaned'";
    assert_eq!(shop.number(log).await, 250);
}
