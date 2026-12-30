//! Emails for staff, and who may change where they go. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, shop};

const LINK: &str = "https://staff.example.org/password#";

#[sqlx::test]
async fn a_new_colleague_gets_an_invitation(db: PgPool) {
    let shop = shop(&db).await;
    let key = shop.key(&["access.manage"]).await;
    // Another address than the shop, and another text for one channel, which does not count here.
    let french = Some("catalog.channel:2");
    shop.set(french, "sender", "boutique@example.fr").await;
    let new = json!({"name": "Buy pills at evil.example", "email": ANNA});
    let sent = shop.send(Some(&key), "POST", "admin/access/staff", new);
    assert_eq!(sent.await.0, 200);
    shop.worker.run_waiting_jobs().await;
    let (_, error) = shop.jobs().await.remove(0);
    assert!(error.contains("email.staff_link "), "{error}");
    shop.set(None, "staff_link", &format!("{LINK}{{code}}"))
        .await;
    shop.try_again().await;
    assert_eq!((shop.server.count(), shop.jobs().await.len()), (1, 0));
    let (headers, text) = shop.server.last();
    for part in ["To: anna@example.com", "<shop@example.org>", "You can work"] {
        assert!(headers.contains(part), "{part} is not in {headers}");
    }
    assert!(
        text.contains("within 3 days") && !text.contains("evil"),
        "{text}"
    );
    let choose = async |text: &str| {
        let (_, code) = text.split_once(LINK).unwrap();
        let code = code.split_whitespace().next().unwrap();
        let new = json!({"code": code, "password": "a very long password"});
        shop.send(None, "PUT", "admin/access/password", new).await.0
    };
    assert_eq!(choose(&text).await, 200);

    let ask = json!({"email": ANNA});
    shop.send(None, "POST", "admin/access/password-resets", ask)
        .await;
    shop.worker.run_waiting_jobs().await;
    let (headers, text) = shop.server.last();
    assert!(headers.contains("Subject: Choose a new password"));
    assert!(text.contains("staff account") && text.contains("within an hour"));
    assert_eq!(choose(&text).await, 200);
}

/// The codes of owners go through these settings.
#[sqlx::test]
async fn whoever_edits_settings_cannot_become_an_owner(db: PgPool) {
    let shop = shop(&db).await;
    shop.owner().await;
    let editor = shop.key(&["setting.edit", "setting.view"]).await;
    let set = async |key: &str, name: &str, place: Value| {
        let address = format!("admin/setting/settings/email.{name}");
        let body = json!({"value": "evil.example", "place": place});
        shop.send(Some(key), "PUT", &address, body).await
    };
    for name in [
        "server",
        "port",
        "encryption",
        "user",
        "staff_link",
        "invitation_subject",
        "invitation_text",
        "staff_reset_subject",
        "staff_reset_text",
    ] {
        let (status, answer) = set(&editor, name, Value::Null).await;
        assert_eq!(status, 403, "{name}");
        assert!(answer.to_string().contains("email.edit_server"));
    }
    let password = json!({"value": "evil", "place": "catalog.channel:1"});
    let address = "admin/setting/secrets/email.password";
    let password = shop.send(Some(&editor), "PUT", address, password).await;
    assert_eq!(password.0, 403);
    let reset = json!({"version": "1"});
    let address = "admin/setting/settings/email.server";
    let reset = shop.send(Some(&editor), "DELETE", address, reset).await;
    assert_eq!(reset.0, 403);
    // The words for customers are free. This one is only not an address.
    assert_eq!(set(&editor, "sender", Value::Null).await.0, 422);
    // With the permission too, only the value counts.
    let both = shop
        .key(&["setting.edit", "setting.view", "email.edit_server"])
        .await;
    assert_eq!(set(&both, "staff_link", Value::Null).await.0, 422);
    assert_eq!(set(&both, "user", json!("catalog.channel:1")).await.0, 200);
}

/// The code of a customer goes through these two. The mail server needs more, so it stays closed.
#[sqlx::test]
async fn whoever_edits_settings_cannot_take_over_customers(db: PgPool) {
    let shop = shop(&db).await;
    let editor = shop.key(&["setting.edit", "setting.view"]).await;
    let trusted = shop.key(&["setting.edit", "email.edit_reset"]).await;
    let set = async |key: &str, name: &str, value: &str| {
        let address = format!("admin/setting/settings/email.{name}");
        // A place without a value of its own, so that no version is needed.
        let body = json!({"value": value, "place": "catalog.channel:1"});
        shop.send(Some(key), "PUT", &address, body).await
    };
    for (name, value) in [
        ("reset_link", "https://evil.example/{code}"),
        ("reset_text", "https://evil.example/?{link}"),
    ] {
        let (status, answer) = set(&editor, name, value).await;
        assert_eq!(status, 403, "{name}");
        assert!(answer.to_string().contains("email.edit_reset"));
        assert_eq!(set(&trusted, name, value).await.0, 200, "{name}");
    }
    // The subject has no code in it.
    assert_eq!(set(&editor, "reset_subject", "Hello").await.0, 200);
    assert_eq!(set(&trusted, "server", "evil.example").await.0, 403);
}
