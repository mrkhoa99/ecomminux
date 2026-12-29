//! The update from a version whose framework kept the sessions. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::access::SESSION_START;
use ecomminux_kernel::{Registry, Status, set_up};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{PASSWORD, session, shop};

/// The text of session 5 is `ecomminux_customer_5`. Some have expired.
const FILL: &str = "
    INSERT INTO kernel.session (customer_id, fingerprint, expires_at)
    SELECT 1 + n % 2, sha256(convert_to('ecomminux_customer_' || n, 'UTF8')),
        now() + CASE WHEN n % 3 = 0 THEN -1 ELSE 1 END * interval '1 day'
    FROM generate_series(1, 30) n";

type Row = (i64, i64, Vec<u8>, String);

async fn rows(db: &PgPool, sql: &'static str) -> Vec<Row> {
    sqlx::query_as(sql).fetch_all(db).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn everybody_stays_signed_in(db: PgPool) {
    // The storage of the framework is still the one of the version before.
    let old = Registry::new(Vec::new()).unwrap();
    let options = db.connect_options();
    set_up(&old, &options, &Status::new(&old)).await.unwrap();
    sqlx::raw_sql(FILL).execute(&db).await.unwrap();
    let before =
        "SELECT id, customer_id, fingerprint, expires_at::text FROM kernel.session ORDER BY id";
    let before = rows(&db, before).await;
    assert_eq!(before.len(), 30);

    let shop = shop(&db).await;
    let after =
        "SELECT id, customer_id, fingerprint, expires_at::text FROM customer.session ORDER BY id";
    assert_eq!(rows(&db, after).await, before);
    let left =
        "SELECT count(*) FROM pg_tables WHERE schemaname = 'kernel' AND tablename = 'session'";
    assert_eq!(shop.number(left).await, 0);

    // The accounts 1 and 2 of the old version. Registering adds a session, and deletes only expired ones.
    session(shop.register("anna@example.com").await);
    session(shop.register("ben@example.com").await);
    for n in 1..=30 {
        let (status, me) = shop.me(&format!("{SESSION_START}{n}")).await;
        if n % 3 == 0 {
            assert_eq!(status, 401, "{n}");
        } else {
            let customer = (1 + n % 2).to_string();
            assert_eq!(
                (status, &me["customer"]),
                (200, &Value::from(customer)),
                "{n}"
            );
        }
    }
    // Signing out still works for an old one, and the next ID is free.
    let first = format!("{SESSION_START}1");
    let address = "customer/sessions";
    let out = shop.send(Some(&first), "DELETE", address, json!({}));
    assert_eq!(out.await.0, 200);
    assert_eq!(shop.me(&first).await.0, 401);
    session(shop.sign_in("anna@example.com", PASSWORD).await);
}
