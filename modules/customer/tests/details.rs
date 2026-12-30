//! Customers change their name, password and email address (spec 089). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{PASSWORD, Shop, mistake, session, shop};

const ANNA: &str = "anna@example.com";
const BEN: &str = "ben@example.com";
const NEW: &str = "anna@example.org";
const OTHER: &str = "another password";

async fn ask(shop: &Shop, who: &str, email: &str, password: &str) -> (u16, Value) {
    let body = json!({"email": email, "password": password, "channel": "web"});
    let address = "customer/me/email-changes";
    let answer = shop.send(Some(who), "POST", address, body).await;
    shop.worker.run_waiting_jobs().await;
    answer
}

async fn confirm(shop: &Shop, who: Option<&str>, code: &str) -> (u16, Value) {
    let body = json!({"code": code});
    shop.send(who, "PUT", "customer/me/email", body).await
}

/// The links and warnings since the last call.
fn mails(shop: &Shop) -> Vec<(String, Option<String>)> {
    std::mem::take(&mut *shop.mailbox.changes.lock().unwrap())
}

/// Who has got a link, and the code in it.
fn link(shop: &Shop) -> (String, String) {
    let link = mails(shop)
        .into_iter()
        .find_map(|(to, code)| Some((to, code?)));
    link.unwrap()
}

async fn email(shop: &Shop, who: &str) -> Value {
    shop.me(who).await.1["email"].clone()
}

#[sqlx::test(migrations = false)]
async fn a_new_name(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    let ben = session(shop.register(BEN).await);
    let set = async |who: Option<&str>, name: &str| {
        shop.send(who, "PUT", "customer/me", json!({"name": name}))
            .await
    };
    assert_eq!(set(Some(&anna), " Anna Müller ").await, (200, Value::Null));
    assert_eq!(shop.me(&anna).await.1["name"], "Anna Müller");
    assert_eq!(shop.me(&ben).await.1["name"], "Anna");
    for wrong in [" ", "a\nb", &"x".repeat(101)] {
        assert_eq!(mistake(&set(Some(&anna), wrong).await), "name invalid");
    }
    assert_eq!(set(None, "Guest").await.0, 401);
}

#[sqlx::test(migrations = false)]
async fn a_new_password_ends_every_other_sign_in(db: PgPool) {
    let shop = shop(&db).await;
    let (_, first) = shop.register(ANNA).await;
    let anna = first["session"].as_str().unwrap();
    let phone = session(shop.sign_in(ANNA, PASSWORD).await);
    let ben = session(shop.register(BEN).await);
    let code = shop.code(ANNA).await;
    let change = async |old: &str, new: &str| {
        let body = json!({"password": old, "new_password": new});
        shop.send(Some(anna), "PUT", "customer/me/password", body)
            .await
    };
    assert_eq!(mistake(&change("guess", OTHER).await), "password wrong");
    assert_eq!(
        mistake(&change(PASSWORD, "short").await),
        "new_password invalid"
    );
    assert_eq!(shop.me(&phone).await.0, 200);

    let answer = change(PASSWORD, OTHER).await;
    assert!(answer.1["device"].is_string());
    let now = session(answer);
    assert_eq!(email(&shop, &now).await, ANNA);
    for old in [anna, &phone] {
        assert_eq!(shop.me(old).await.0, 401);
    }
    assert_eq!(shop.me(&ben).await.0, 200);
    let devices = "SELECT count(*) FROM customer.device WHERE account_id = 1";
    assert_eq!(shop.number(devices).await, 1, "only the new one");
    assert_eq!(mistake(&shop.choose(&code, PASSWORD).await), "code invalid");
    assert_eq!(
        mistake(&shop.sign_in(ANNA, PASSWORD).await),
        "password wrong"
    );
    session(shop.sign_in(ANNA, OTHER).await);
}

#[sqlx::test(migrations = false)]
async fn a_new_address_counts_after_the_link(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    let ben = session(shop.register(BEN).await);
    let old_code = shop.code(ANNA).await;
    assert_eq!(
        mistake(&ask(&shop, &anna, NEW, "guess").await),
        "password wrong"
    );
    assert_eq!(
        mistake(&ask(&shop, &anna, ANNA, PASSWORD).await),
        "email same"
    );
    assert!(mails(&shop).is_empty());

    // As it is saved, in small letters.
    assert_eq!(
        ask(&shop, &anna, " Anna@Example.org", PASSWORD).await,
        (200, Value::Null)
    );
    let mut sent = mails(&shop);
    sent.sort();
    assert_eq!(
        (&*sent[0].0, sent[0].1.is_none()),
        (ANNA, true),
        "the warning"
    );
    assert_eq!((&*sent[1].0, sent.len()), (NEW, 2));
    let code = sent[1].1.clone().unwrap();
    assert_eq!(email(&shop, &anna).await, ANNA);
    assert_eq!(
        mistake(&shop.sign_in(NEW, PASSWORD).await),
        "password wrong"
    );

    // The link alone changes nothing: a stranger can have got it after a typing mistake.
    assert_eq!(confirm(&shop, None, &code).await.0, 401);
    assert_eq!(
        mistake(&confirm(&shop, Some(&ben), &code).await),
        "code invalid"
    );
    assert_eq!(email(&shop, &ben).await, BEN);

    assert_eq!(confirm(&shop, Some(&anna), &code).await, (200, Value::Null));
    assert_eq!(email(&shop, &anna).await, NEW);
    session(shop.sign_in(NEW, PASSWORD).await);
    assert_eq!(
        mistake(&shop.sign_in(ANNA, PASSWORD).await),
        "password wrong"
    );
    // Once only. And whoever reads the old mailbox cannot choose a new password.
    assert_eq!(
        mistake(&confirm(&shop, Some(&anna), &code).await),
        "code invalid"
    );
    assert_eq!(
        mistake(&shop.choose(&old_code, OTHER).await),
        "code invalid"
    );
}

#[sqlx::test(migrations = false)]
async fn a_link_stops_working(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    // A newer one replaces it.
    ask(&shop, &anna, "wrong@example.org", PASSWORD).await;
    let (_, first) = link(&shop);
    ask(&shop, &anna, NEW, PASSWORD).await;
    let (_, second) = link(&shop);
    assert_eq!(
        mistake(&confirm(&shop, Some(&anna), &first).await),
        "code invalid"
    );
    // An hour is over.
    let hour = "interval '61 minutes'";
    shop.sql(&format!(
        "UPDATE customer.email_change SET expires_at = expires_at - {hour}"
    ))
    .await;
    assert_eq!(
        mistake(&confirm(&shop, Some(&anna), &second).await),
        "code invalid"
    );

    // The owner sees the warning, and chooses a new password.
    ask(&shop, &anna, NEW, PASSWORD).await;
    let (_, thief) = link(&shop);
    let code = shop.code(ANNA).await;
    let owner = session(shop.choose(&code, OTHER).await);
    assert_eq!(confirm(&shop, Some(&anna), &thief).await.0, 401);
    assert_eq!(
        mistake(&confirm(&shop, Some(&owner), &thief).await),
        "code invalid"
    );
    assert_eq!(email(&shop, &owner).await, ANNA);
}

/// The answer is the same, and no link goes out. Somebody can also register the address while the link is on its way.
#[sqlx::test(migrations = false)]
async fn an_address_that_somebody_has(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    shop.register(BEN).await;
    assert_eq!(ask(&shop, &anna, BEN, PASSWORD).await, (200, Value::Null));
    assert_eq!(mails(&shop), [(ANNA.to_owned(), None)]);

    ask(&shop, &anna, NEW, PASSWORD).await;
    let (_, code) = link(&shop);
    shop.register(NEW).await;
    assert_eq!(
        mistake(&confirm(&shop, Some(&anna), &code).await),
        "email taken"
    );
    assert_eq!(email(&shop, &anna).await, ANNA);
}

#[sqlx::test(migrations = false)]
async fn nobody_can_fill_a_mailbox(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    for _ in 0..3 {
        assert_eq!(ask(&shop, &anna, NEW, PASSWORD).await.0, 200);
    }
    assert_eq!(
        mistake(&ask(&shop, &anna, NEW, PASSWORD).await),
        "email too_often"
    );
    assert_eq!(mails(&shop).len(), 6);
    // Another account does not help. Its own mailbox still gets the warning.
    let ben = session(shop.register(BEN).await);
    assert_eq!(ask(&shop, &ben, NEW, PASSWORD).await, (200, Value::Null));
    assert_eq!(mails(&shop), [(BEN.to_owned(), None)]);
}

/// Also if the change has happened before the mail server works again.
#[sqlx::test(migrations = false)]
async fn a_message_that_failed_is_sent_again(db: PgPool) {
    let shop = shop(&db).await;
    let anna = session(shop.register(ANNA).await);
    shop.mailbox.fails.store(true, Ordering::Relaxed);
    ask(&shop, &anna, NEW, PASSWORD).await;
    let (_, first) = link(&shop);
    shop.mailbox.fails.store(false, Ordering::Relaxed);
    let link_now = "UPDATE kernel.job SET next_at = now() WHERE kind = 'customer.send_email_link'";
    shop.sql(link_now).await;
    shop.worker.run_waiting_jobs().await;
    let (_, second) = link(&shop);
    assert_eq!(
        mistake(&confirm(&shop, Some(&anna), &first).await),
        "code invalid"
    );
    assert_eq!(confirm(&shop, Some(&anna), &second).await.0, 200);
    shop.sql("UPDATE kernel.job SET next_at = now()").await;
    shop.worker.run_waiting_jobs().await;
    assert_eq!(mails(&shop), [(ANNA.to_owned(), None)], "the old address");
    // No job has an address or a code.
    assert_eq!(
        shop.number("SELECT count(*) FROM kernel.job WHERE kind LIKE 'customer.%'")
            .await,
        0
    );
}
