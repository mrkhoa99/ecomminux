//! Strangers who guess cannot keep a customer out of a device that is known. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{PASSWORD, Shop, mistake, session, shop};

const ANNA: &str = "anna@example.com";
const NEW: &str = "another password";
const OF_STRANGERS: &str = "SELECT failures::bigint FROM customer.account WHERE id = 1";
const DEVICES: &str = "SELECT count(*) FROM customer.device";

async fn sign_in(shop: &Shop, email: &str, password: &str, device: &str) -> (u16, Value) {
    let body = json!({"email": email, "password": password, "device": device});
    shop.send(None, "POST", "customer/sessions", body).await
}

fn device((status, answer): &(u16, Value)) -> String {
    assert_eq!(*status, 200, "{answer}");
    let text = answer["device"].as_str().unwrap();
    assert!(text.starts_with("ecomminux_customer_device_"), "{text}");
    text.to_owned()
}

/// A stranger guesses until nobody can sign in without a known device.
async fn block(shop: &Shop) {
    while mistake(&shop.sign_in(ANNA, "guess").await) != "password blocked" {}
    let right = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&right), "password blocked");
}

#[sqlx::test(migrations = false)]
async fn a_known_device_signs_in_during_an_attack(db: PgPool) {
    let shop = shop(&db).await;
    let phone = device(&shop.register(ANNA).await);
    let laptop = device(&shop.sign_in(ANNA, PASSWORD).await);
    block(&shop).await;
    for text in [&phone, &laptop, &phone] {
        let answer = sign_in(&shop, ANNA, PASSWORD, text).await;
        // It has its text already.
        assert!(answer.1.get("device").is_none(), "{}", answer.1);
        session(answer);
    }
    assert_eq!(shop.number(DEVICES).await, 2);
    // The stranger gets no more tries by it.
    assert_eq!(shop.number(OF_STRANGERS).await, 10);
    assert_eq!(
        mistake(&shop.sign_in(ANNA, "guess").await),
        "password blocked"
    );
}

#[sqlx::test(migrations = false)]
async fn a_known_device_cannot_guess_for_ever(db: PgPool) {
    let shop = shop(&db).await;
    let phone = device(&shop.register(ANNA).await);
    let laptop = device(&shop.sign_in(ANNA, PASSWORD).await);
    for _ in 0..10 {
        let answer = sign_in(&shop, ANNA, "guess", &phone).await;
        assert_eq!(mistake(&answer), "password wrong");
    }
    let right = sign_in(&shop, ANNA, PASSWORD, &phone).await;
    assert_eq!(mistake(&right), "password blocked");
    // It is only this one.
    session(sign_in(&shop, ANNA, PASSWORD, &laptop).await);
    session(shop.sign_in(ANNA, PASSWORD).await);
    shop.sql("UPDATE customer.device SET failed_at = now() - interval '14 minutes'")
        .await;
    let right = sign_in(&shop, ANNA, PASSWORD, &phone).await;
    assert_eq!(mistake(&right), "password blocked");
    shop.sql("UPDATE customer.device SET failed_at = now() - interval '16 minutes'")
        .await;
    session(sign_in(&shop, ANNA, PASSWORD, &phone).await);
    assert_eq!(
        shop.number("SELECT max(failures)::bigint FROM customer.device")
            .await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_device_is_only_known_for_its_account(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let of_ben = device(&shop.register("ben@example.com").await);
    block(&shop).await;
    for text in [of_ben.as_str(), "", "unknown", "ecomminux_customer_device_"] {
        let answer = sign_in(&shop, ANNA, PASSWORD, text).await;
        assert_eq!(mistake(&answer), "password blocked", "{text}");
    }
    // It is no sign-in.
    assert_eq!(shop.me(&of_ben).await.0, 401);
    // Two people share a browser, so the text of the other one is sent.
    shop.sql("UPDATE customer.account SET failures = 0").await;
    let own = device(&sign_in(&shop, ANNA, PASSWORD, &of_ben).await);
    assert_ne!(own, of_ben);
}

#[sqlx::test(migrations = false)]
async fn a_new_password_forgets_the_devices(db: PgPool) {
    let shop = shop(&db).await;
    let old = device(&shop.register(ANNA).await);
    block(&shop).await;
    let code = shop.code(ANNA).await;
    let new = device(&shop.choose(&code, NEW).await);
    while mistake(&shop.sign_in(ANNA, "guess").await) != "password blocked" {}
    assert_eq!(
        mistake(&sign_in(&shop, ANNA, NEW, &old).await),
        "password blocked"
    );
    session(sign_in(&shop, ANNA, NEW, &new).await);
    assert_eq!(shop.number(DEVICES).await, 1);
}

/// Otherwise somebody who knows the password could collect tries for later.
#[sqlx::test(migrations = false)]
async fn only_the_last_five_devices_are_known(db: PgPool) {
    let shop = shop(&db).await;
    let first = device(&shop.register(ANNA).await);
    let second = device(&shop.sign_in(ANNA, PASSWORD).await);
    for _ in 0..3 {
        shop.sign_in(ANNA, PASSWORD).await;
    }
    session(sign_in(&shop, ANNA, PASSWORD, &first).await);
    shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(shop.number(DEVICES).await, 5);
    block(&shop).await;
    session(sign_in(&shop, ANNA, PASSWORD, &first).await);
    let answer = sign_in(&shop, ANNA, PASSWORD, &second).await;
    assert_eq!(mistake(&answer), "password blocked");
    // Unused for a year, also of other customers.
    shop.sql("UPDATE customer.device SET used_at = now() - interval '366 days'")
        .await;
    shop.register("ben@example.com").await;
    assert_eq!(shop.number(DEVICES).await, 1);
}

/// The right password was checked before the tenth wrong one was saved, and arrives after it.
#[sqlx::test(migrations = false)]
async fn a_block_counts_also_for_a_password_that_is_checked_now(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let phone = device(&shop.register(ANNA).await);
    let mut other = db.begin().await.unwrap();
    let block = "UPDATE customer.device SET failures = 10, failed_at = clock_timestamp()";
    sqlx::raw_sql(block).execute(&mut *other).await.unwrap();
    let own = Arc::clone(&shop);
    let right = tokio::spawn(async move { sign_in(&own, ANNA, PASSWORD, &phone).await });
    let sql = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    while shop.number(sql).await == 0 {
        assert!(!right.is_finished());
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    other.commit().await.unwrap();
    assert_eq!(mistake(&right.await.unwrap()), "password blocked");
}
