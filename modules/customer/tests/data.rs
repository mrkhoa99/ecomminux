//! Customers get their data, and have their account deleted (spec 088). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{PASSWORD, Shop, TEST, mistake, session, shop};
use tokio::time::sleep;

const ANNA: &str = "anna@example.com";
const BEN: &str = "ben@example.com";

/// The key of an app with these permissions.
async fn key(shop: &Shop, name: &str, permissions: &[&str]) -> String {
    let database = &shop.database;
    let app = AddApp {
        name: name.to_owned(),
    };
    let caller = database.execute(&TEST, &app).await.unwrap();
    let role = AddRole {
        name: name.to_owned(),
        permissions: permissions.iter().map(|&one| one.to_owned()).collect(),
    };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    key.reveal().to_owned()
}

/// Has an address, a cart, a known device, a code for a new password and a wish for another email address.
async fn full(shop: &Shop, email: &str) -> String {
    let who = session(shop.register(email).await);
    let address =
        json!({"name": "Anna Long", "street": "1 Road", "city": "Paris", "country": "FR"});
    let line = json!({"variant": "1", "quantity": 2});
    for (address, body) in [
        ("customer/addresses", json!({"address": address})),
        ("cart/channels/web/lines", line),
    ] {
        let (status, answer) = shop.send(Some(&who), "POST", address, body).await;
        assert_eq!(status, 200, "{answer}");
    }
    shop.code(email).await;
    let change = json!({"email": format!("new-{email}"), "password": PASSWORD, "channel": "web"});
    let asked = shop.send(Some(&who), "POST", "customer/me/email-changes", change);
    assert_eq!(asked.await, (200, Value::Null));
    who
}

async fn delete(shop: &Shop, who: Option<&str>, password: &str) -> (u16, Value) {
    let body = json!({"password": password});
    shop.send(who, "DELETE", "customer/me", body).await
}

/// How many rows of a customer each table has.
async fn rows(shop: &Shop, id: i64) -> Vec<i64> {
    let mut rows = Vec::new();
    for sql in [
        format!("customer.account WHERE id = {id}"),
        format!("customer.address WHERE account_id = {id}"),
        format!("customer.session WHERE customer_id = {id}"),
        format!("customer.device WHERE account_id = {id}"),
        format!("customer.reset WHERE account_id = {id}"),
        format!("cart.cart WHERE owner = 'customer {id}'"),
        format!("customer.email_change WHERE account_id = {id}"),
    ] {
        rows.push(shop.number(&format!("SELECT count(*) FROM {sql}")).await);
    }
    rows
}

#[sqlx::test(migrations = false)]
async fn a_customer_deletes_the_own_account(db: PgPool) {
    let shop = shop(&db).await;
    let anna = full(&shop, ANNA).await;
    let ben = full(&shop, BEN).await;
    let phone = session(shop.sign_in(ANNA, PASSWORD).await);

    // Nobody deletes an account by mistake, or with only a stolen session.
    let wrong = delete(&shop, Some(&anna), "guess").await;
    assert_eq!(mistake(&wrong), "password wrong");
    assert_eq!(delete(&shop, None, PASSWORD).await.0, 401, "a guest");
    assert_eq!(rows(&shop, 1).await, [1, 1, 2, 2, 1, 1, 1]);

    let gone = delete(&shop, Some(&anna), PASSWORD).await;
    assert_eq!(gone, (200, Value::Null));
    assert_eq!(rows(&shop, 1).await, [0; 7]);
    // Every device is signed out, and only of this customer.
    for who in [&anna, &phone] {
        assert_eq!(shop.me(who).await.0, 401);
    }
    assert_eq!(rows(&shop, 2).await, [1; 7]);
    assert_eq!(shop.me(&ben).await.0, 200);
    let unknown = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&unknown), "password wrong");
    let sql = "SELECT concat_ws(' ', kind, record_id, action) FROM kernel.change
         WHERE action = 'deleted' ORDER BY 1";
    let expected = [
        "cart.cart 1 deleted",
        "customer.account 1 deleted",
        "customer.address 1 deleted",
    ];
    assert_eq!(shop.texts(sql).await, expected);

    // The address is free. It is somebody new, who gets nothing of the old account.
    let (_, again) = shop.register(ANNA).await;
    assert_eq!(again["customer"], "3");
}

#[sqlx::test(migrations = false)]
async fn guesses_count_as_for_signing_in(db: PgPool) {
    let shop = shop(&db).await;
    let (_, anna) = shop.register(ANNA).await;
    let who = anna["session"].as_str().unwrap();
    for _ in 0..10 {
        let wrong = delete(&shop, Some(who), "guess").await;
        assert_eq!(mistake(&wrong), "password wrong");
    }
    let right = delete(&shop, Some(who), PASSWORD).await;
    assert_eq!(mistake(&right), "password blocked");
    // A stranger can cause this too, but not on a known device.
    let body = json!({"password": PASSWORD, "device": anna["device"]});
    let gone = shop.send(Some(who), "DELETE", "customer/me", body).await;
    assert_eq!(gone.0, 200, "{}", gone.1);
}

#[sqlx::test(migrations = false)]
async fn staff_need_their_own_permissions(db: PgPool) {
    let shop = shop(&db).await;
    full(&shop, ANNA).await;
    full(&shop, BEN).await;
    let others = key(&shop, "others", &["customer.view", "customer.edit"]).await;
    let exporter = key(&shop, "exporter", &["customer.export"]).await;
    let deleter = key(&shop, "deleter", &["customer.delete"]).await;
    let (one, data) = (
        "admin/customer/accounts/1",
        "admin/customer/accounts/1/data",
    );
    let send = async |who: &str, method: &str, address: &str| {
        let answer = shop.send(Some(who), method, address, json!({})).await;
        (answer.0, answer.1["account"]["email"].clone())
    };
    assert_eq!(send(&others, "GET", data).await.0, 403);
    assert_eq!(send(&deleter, "GET", data).await.0, 403);
    assert_eq!(send(&exporter, "GET", data).await, (200, json!(ANNA)));
    assert_eq!(send(&others, "DELETE", one).await.0, 403);
    assert_eq!(send(&exporter, "DELETE", one).await.0, 403);
    assert_eq!(rows(&shop, 1).await, [1; 7]);
    assert_eq!(send(&deleter, "DELETE", one).await.0, 200);
    assert_eq!(
        (rows(&shop, 1).await, rows(&shop, 2).await),
        (vec![0; 7], vec![1; 7])
    );
    assert_eq!(send(&deleter, "DELETE", one).await.0, 404);
    assert_eq!(send(&exporter, "GET", data).await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn a_customer_gets_the_own_data(db: PgPool) {
    let shop = shop(&db).await;
    let anna = full(&shop, ANNA).await;
    full(&shop, BEN).await;
    let (status, mut data) = shop
        .send(Some(&anna), "GET", "customer/me/data", Value::Null)
        .await;
    assert_eq!(status, 200, "{data}");
    // No hash, fingerprint or text of a secret.
    let text = data.to_string();
    for secret in [
        "argon2",
        "password",
        "fingerprint",
        "ecomminux_customer",
        BEN,
    ] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    assert!(data["account"]["created_at"].take().is_string());
    for times in ["sessions_until", "devices_used_at"] {
        let times = data["sign_ins"][times].take();
        assert_eq!(times.as_array().unwrap().len(), 1);
    }
    assert!(data["email_changes"][0]["asked_at"].take().is_string());
    let expected = json!({
        "email_changes": [{"email": "new-anna@example.com", "asked_at": null}],
        "account": {"customer": "1", "name": "Anna", "email": ANNA, "created_at": null},
        "addresses": [{"usual": true, "name": "Anna Long", "company": null, "street": "1 Road", "city": "Paris",
            "region": null, "postcode": null, "country": "FR", "phone": null}],
        "sign_ins": {"sessions_until": null, "devices_used_at": null},
        "cart_lines": [{"channel": "web", "variant": "1", "quantity": "2"}],
    });
    assert_eq!(data, expected);
    let guest = shop
        .send(None, "GET", "customer/me/data", Value::Null)
        .await;
    assert_eq!(guest.0, 401);
}

/// A request that has begun before the deletion must not leave something behind. This is also why no order can be missing in the list of
/// orders of deleted customers.
#[sqlx::test(migrations = false)]
async fn a_deletion_waits_for_running_requests(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    let deleter = key(&shop, "deleter", &["customer.delete"]).await;
    // Somebody holds the place of the cart, so the request of Anna waits in the middle.
    let mut other = db.begin().await.unwrap();
    let sql = "INSERT INTO cart.cart (owner, channel_id) VALUES ('customer 1', 1)";
    sqlx::query(sql).execute(&mut *other).await.unwrap();
    let line = json!({"variant": "1", "quantity": 1});
    let adding = shop.send(Some(&anna), "POST", "cart/channels/web/lines", line);
    let deleting = async {
        sleep(Duration::from_millis(500)).await;
        shop.send(
            Some(&deleter),
            "DELETE",
            "admin/customer/accounts/1",
            json!({}),
        )
        .await
    };
    let release = async {
        sleep(Duration::from_millis(1500)).await;
        other.rollback().await.unwrap();
    };
    let (added, deleted, ()) = tokio::join!(adding, deleting, release);
    assert_eq!(
        (added.0, deleted.0),
        (200, 200),
        "{} {}",
        added.1,
        deleted.1
    );
    assert_eq!(rows(&shop, 1).await, [0; 7]);
}
