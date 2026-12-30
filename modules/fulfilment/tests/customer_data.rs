//! What is left of a customer whose account is deleted, with all modules that know customers (spec 088). Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use axum::body::Body;
use axum::http::Request;
use download::Downloads;
use ecomminux_kernel::Module;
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
            json!({"country": "FR"}),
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
