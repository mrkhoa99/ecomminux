//! Strangers who guess cannot keep staff out of a device that is known. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use access::api::{SignInStep, add_step};
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, PASSWORD, Shop, problem, session, shop, shop_with};

const NEW: &str = "another long password";
const OF_STRANGERS: &str = "SELECT failures::bigint FROM access.login WHERE caller_id = 2";

/// Everybody except the owner needs a code from the phone.
struct Phone;

impl Module for Phone {
    fn name(&self) -> &'static str {
        "phone"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_step(Arc::new(Self))]
    }
}

impl SignInStep for Phone {
    fn name(&self) -> &'static str {
        "phone_code"
    }
    fn is_needed<'a>(&'a self, _: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move { Ok(staff != 1) })
    }
    fn check<'a>(&'a self, _: &'a Database, _: i64, answer: &'a str) -> Answering<'a, bool> {
        Box::pin(async move { Ok(answer == "123456") })
    }
}

async fn sign_in(shop: &Shop, password: &str, device: &str) -> (u16, Value) {
    let body = json!({"email": ANNA, "password": password, "device": device});
    shop.send(None, "POST", "admin/access/sessions", body).await
}

async fn answer(shop: &Shop, open: &Value, answer: &str) -> (u16, Value) {
    let body = json!({"continue": open["continue"], "step": "phone_code", "answer": answer});
    shop.send(None, "POST", "admin/access/sessions/steps", body)
        .await
}

fn device((status, answer): &(u16, Value)) -> String {
    assert_eq!(*status, 200, "{answer}");
    let text = answer["device"].as_str().unwrap();
    assert!(text.starts_with("ecomminux_staff_device_"), "{text}");
    text.to_owned()
}

fn code(answer: &(u16, Value)) -> String {
    problem(answer).1
}

/// A stranger guesses until nobody can sign in without a known device.
async fn block(shop: &Shop) {
    while code(&shop.sign_in(ANNA, "guess").await) != "blocked" {}
}

#[sqlx::test(migrations = false)]
async fn a_known_device_signs_in_during_an_attack(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let laptop = device(&shop.sign_in(ANNA, PASSWORD).await);
    block(&shop).await;
    assert_eq!(code(&shop.sign_in(ANNA, PASSWORD).await), "blocked");
    let known = sign_in(&shop, PASSWORD, &laptop).await;
    assert!(known.1.get("device").is_none(), "{}", known.1);
    session(known);
    // The stranger gets no more tries by it.
    assert_eq!(shop.number(OF_STRANGERS).await, 10);
    // The device cannot guess for ever.
    for _ in 0..10 {
        assert_eq!(code(&sign_in(&shop, "guess", &laptop).await), "wrong");
    }
    assert_eq!(code(&sign_in(&shop, PASSWORD, &laptop).await), "blocked");
    // The text of somebody else, and one that is no sign-in.
    let of_owner = shop.sign_in(support::OWNER, PASSWORD).await;
    assert_eq!(
        code(&sign_in(&shop, PASSWORD, &device(&of_owner)).await),
        "blocked"
    );
    assert_eq!(shop.ask(&laptop, "GET", "me", Value::Null).await.0, 401);
}

#[sqlx::test(migrations = false)]
async fn the_steps_count_for_the_device(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    shop.colleague_with_step(ANNA).await;
    // The password alone does not make a device known.
    let (_, open) = shop.sign_in(ANNA, PASSWORD).await;
    assert!(open.get("device").is_none(), "{open}");
    let laptop = device(&answer(&shop, &open, "123456").await);
    block(&shop).await;
    let (_, open) = sign_in(&shop, PASSWORD, &laptop).await;
    assert!(open.get("device").is_none(), "{open}");
    for _ in 0..4 {
        assert_eq!(code(&answer(&shop, &open, "000000").await), "wrong");
    }
    let done = answer(&shop, &open, "123456").await;
    assert!(done.1.get("device").is_none(), "{}", done.1);
    session(done);
    // Passwords and codes count together.
    let (_, open) = sign_in(&shop, PASSWORD, &laptop).await;
    for _ in 0..5 {
        assert_eq!(code(&answer(&shop, &open, "000000").await), "wrong");
        assert_eq!(code(&sign_in(&shop, "guess", &laptop).await), "wrong");
    }
    assert_eq!(code(&answer(&shop, &open, "123456").await), "blocked");
    assert_eq!(code(&sign_in(&shop, PASSWORD, &laptop).await), "blocked");
}

/// The stranger goes on while the staff member looks for the phone.
#[sqlx::test(migrations = false)]
async fn a_new_password_works_during_an_attack(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    let (_, open) = shop.colleague_with_step(ANNA).await;
    let old = device(&(200, open));
    block(&shop).await;
    let chosen = shop.choose(&shop.reset(ANNA).await, NEW).await;
    let new = device(&chosen);
    block(&shop).await;
    let done = answer(&shop, &chosen.1, "123456").await;
    assert!(done.1.get("device").is_none(), "{}", done.1);
    session(done);
    assert_eq!(code(&sign_in(&shop, NEW, &old).await), "blocked");
    assert_eq!(sign_in(&shop, NEW, &new).await.0, 200);
    assert_eq!(
        shop.number("SELECT count(*) FROM access.device WHERE caller_id = 2")
            .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn switching_off_forgets_the_devices(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let owner = shop.owner().await;
    let laptop = device(&shop.sign_in(ANNA, PASSWORD).await);
    for change in ["switch-off", "switch-on"] {
        let done = shop
            .ask(&owner, "POST", &format!("staff/2/{change}"), json!({}))
            .await;
        assert_eq!(done.0, 200, "{}", done.1);
    }
    block(&shop).await;
    assert_eq!(code(&sign_in(&shop, PASSWORD, &laptop).await), "blocked");
}
