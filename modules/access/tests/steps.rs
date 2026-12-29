//! Other modules make the sign-in harder. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use access::AccessControl;
use access::api::{BEFORE_PASSWORD, BEFORE_SIGN_IN, NewPassword, SignInStep, SigningIn, add_step};
use axum::Extension;
use axum::extract::ConnectInfo;
use ecomminux_kernel::Module;
use ecomminux_kernel::access::{Access, Answering};
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::hook::{Checking, Hook};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, OWNER, PASSWORD, Shop, problem, session, shop, shop_with};

/// SC-005: everybody except the owner needs a code from the phone.
struct Phone;

impl Module for Phone {
    fn name(&self) -> &'static str {
        "phone"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_step(Arc::new(PhoneCode))]
    }
}

struct PhoneCode;

impl SignInStep for PhoneCode {
    fn name(&self) -> &'static str {
        "phone_code"
    }
    fn is_needed<'a>(&'a self, _: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move { Ok(staff != 1) })
    }
    fn check<'a>(&'a self, _: &'a Database, _: i64, answer: &'a str) -> Answering<'a, bool> {
        Box::pin(async move {
            match answer {
                "broken" => Err(CommandError::internal("the phone is broken")),
                _ => Ok(answer == "123456"),
            }
        })
    }
}

/// A second step, and rules.
struct Strict;

impl Module for Strict {
    fn name(&self) -> &'static str {
        "strict"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["phone"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            add_step(Arc::new(HardwareKey)),
            Hook::check(&BEFORE_SIGN_IN, only_known_staff),
            Hook::check(&BEFORE_PASSWORD, no_common_password),
        ]
    }
}

struct HardwareKey;

impl SignInStep for HardwareKey {
    fn name(&self) -> &'static str {
        "hardware_key"
    }
    fn is_needed<'a>(&'a self, _: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move {
            match staff {
                1 => Ok(false),
                2 | 3 => Ok(true),
                _ => Err(CommandError::internal("the key server is broken")),
            }
        })
    }
    fn check<'a>(&'a self, _: &'a Database, _: i64, answer: &'a str) -> Answering<'a, bool> {
        Box::pin(async move { Ok(answer == "touched") })
    }
}

async fn only_known_staff(mut checking: Checking<'_, SigningIn>) -> Result<(), CommandError> {
    if checking.input.staff == 3 {
        checking.refuse("network", "forbidden", "Sign in at the office");
    }
    Ok(())
}

/// Only the office.
struct Office;

impl Module for Office {
    fn name(&self) -> &'static str {
        "office"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SIGN_IN, only_in_the_office)]
    }
}

async fn only_in_the_office(mut checking: Checking<'_, SigningIn>) -> Result<(), CommandError> {
    let office = "203.0.113.5".parse::<IpAddr>().ok();
    if checking.input.staff != 1 && checking.input.sender != office {
        checking.refuse("network", "forbidden", "Sign in at the office");
    }
    Ok(())
}

async fn no_common_password(mut checking: Checking<'_, NewPassword>) -> Result<(), CommandError> {
    if checking.input.password.contains("password1234") {
        checking.refuse("password", "common", "Many people have this password");
    }
    Ok(())
}

async fn answer(shop: &Shop, open: &Value, step: &str, answer: &str) -> (u16, Value) {
    let body = json!({"continue": open["continue"], "step": step, "answer": answer});
    shop.send(None, "POST", "admin/access/sessions/steps", body)
        .await
}

/// Adds Anna, staff member 2, who has chosen the password but not finished the sign-in.
async fn add(shop: &Shop, email: &str) -> (u16, Value) {
    let owner = shop.owner().await;
    let new = json!({"name": "Anna", "email": email});
    assert_eq!(shop.ask(&owner, "POST", "staff", new).await.0, 200);
    shop.worker.run_waiting_jobs().await;
    shop.choose(&shop.last_code(), PASSWORD).await
}

#[sqlx::test(migrations = false)]
async fn a_step_comes_before_the_sign_in(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    // Also after a new password. The code shows only who reads the mailbox.
    let (_, chosen) = add(&shop, ANNA).await;
    assert_eq!(chosen["step"], "phone_code");
    let (status, open) = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(status, 200);
    assert_eq!(
        (&open["step"], &open["session"]),
        (&json!("phone_code"), &Value::Null)
    );
    // It is no sign-in.
    let text = open["continue"].as_str().unwrap();
    assert_eq!(shop.ask(text, "GET", "me", Value::Null).await.0, 401);
    let sql = "SELECT count(*) FROM access.session WHERE caller_id = 2";
    assert_eq!(shop.number(sql).await, 0);

    let wrong = answer(&shop, &open, "phone_code", "000000").await;
    assert_eq!(problem(&wrong), ("answer".to_owned(), "wrong".to_owned()));
    let other = answer(&shop, &open, "hardware_key", "123456").await;
    assert_eq!(problem(&other).0, "step");
    // An error never lets anybody in.
    assert_eq!(answer(&shop, &open, "phone_code", "broken").await.0, 500);
    assert_eq!(shop.number(sql).await, 0);
    let signed_in = session(answer(&shop, &open, "phone_code", "123456").await);
    assert_eq!(shop.ask(&signed_in, "GET", "me", Value::Null).await.0, 200);
    // Only once.
    let again = answer(&shop, &open, "phone_code", "123456").await;
    assert_eq!(problem(&again).0, "continue");
    let sql = "SELECT failures::bigint FROM access.login WHERE caller_id = 2";
    assert_eq!(shop.number(sql).await, 0);
    // The owner needs no step.
    session(shop.sign_in(OWNER, PASSWORD).await);
}

#[sqlx::test(migrations = false)]
async fn nobody_can_guess_the_answer_of_a_step(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    add(&shop, ANNA).await;
    let mut wrong = 0;
    // The right password again and again gives no more tries.
    for _ in 0..4 {
        let (status, open) = shop.sign_in(ANNA, PASSWORD).await;
        if status != 200 {
            break;
        }
        for _ in 0..3 {
            let answer = answer(&shop, &open, "phone_code", "000000").await;
            wrong += usize::from(problem(&answer).1 == "wrong");
        }
    }
    assert_eq!(wrong, 10);
    assert_eq!(problem(&shop.sign_in(ANNA, PASSWORD).await).1, "blocked");
    // The right answer is too late too.
    shop.sql("UPDATE access.login SET failures = 9").await;
    let (_, open) = shop.sign_in(ANNA, PASSWORD).await;
    shop.sql("UPDATE access.login SET failures = 10, failed_at = now()")
        .await;
    let late = answer(&shop, &open, "phone_code", "123456").await;
    assert_eq!(problem(&late).1, "blocked");
}

#[sqlx::test(migrations = false)]
async fn an_open_step_ends(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    add(&shop, ANNA).await;
    for end in [
        "UPDATE access.open_step SET expires_at = now()",
        "UPDATE access.caller SET active = false WHERE id = 2",
    ] {
        shop.sql("UPDATE access.caller SET active = true").await;
        let (_, open) = shop.sign_in(ANNA, PASSWORD).await;
        shop.sql(end).await;
        let late = answer(&shop, &open, "phone_code", "123456").await;
        assert_eq!(problem(&late).0, "continue", "{end}");
    }
    shop.sql("UPDATE access.caller SET active = true").await;
    let (_, open) = shop.sign_in(ANNA, PASSWORD).await;
    // A new password ends it too.
    let code = shop.reset(ANNA).await;
    shop.choose(&code, "another long password").await;
    let late = answer(&shop, &open, "phone_code", "123456").await;
    assert_eq!(problem(&late).0, "continue");
}

#[sqlx::test(migrations = false)]
async fn two_modules_need_both_steps(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone), Box::new(Strict)]).await;
    add(&shop, ANNA).await;
    let (_, first) = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(first["step"], "phone_code");
    let (_, second) = answer(&shop, &first, "phone_code", "123456").await;
    assert_eq!(
        (&second["step"], &second["session"]),
        (&json!("hardware_key"), &Value::Null)
    );
    assert_eq!(answer(&shop, &second, "phone_code", "123456").await.0, 422);
    session(answer(&shop, &second, "hardware_key", "touched").await);
}

#[sqlx::test(migrations = false)]
async fn a_rule_refuses_a_sign_in_or_a_password(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone), Box::new(Strict)]).await;
    add(&shop, ANNA).await;
    let code = shop.reset(ANNA).await;
    let common = shop.choose(&code, "password1234").await;
    assert_eq!(
        problem(&common),
        ("password".to_owned(), "common".to_owned())
    );
    // It has not used up the code.
    assert_eq!(shop.choose(&code, "another long password").await.0, 200);
    // Staff member 3 is refused by the rule, and a step of 4 has an error.
    assert_eq!(problem(&add(&shop, "ben@example.com").await).1, "forbidden");
    let refused = shop.sign_in("ben@example.com", PASSWORD).await;
    assert_eq!(problem(&refused).0, "network");
    let sql = "SELECT count(*) FROM audit.entry
         WHERE command = 'access.sign_in' AND result = 'invalid_input' AND caller = 'staff 3'";
    assert_eq!(shop.number(sql).await, 2);
    let (_, open) = add(&shop, "chi@example.com").await;
    assert_eq!(answer(&shop, &open, "phone_code", "123456").await.0, 500);
    let sql = "SELECT count(*) FROM access.session WHERE caller_id > 1";
    assert_eq!(shop.number(sql).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_rule_knows_the_network_address(db: PgPool) {
    let mut shop = shop_with(&db, vec![Box::new(Office)]).await;
    // Without the limits, the server does not know the address.
    assert_eq!(problem(&add(&shop, ANNA).await).0, "network");
    let router = shop.router.clone();
    for (address, status) in [("203.0.113.5", 200), ("203.0.113.6", 422)] {
        let peer = SocketAddr::new(address.parse().unwrap(), 1234);
        shop.router = shop.limited.clone().layer(Extension(ConnectInfo(peer)));
        let code = shop.reset(ANNA).await;
        assert_eq!(shop.choose(&code, PASSWORD).await.0, status, "{address}");
        assert_eq!(shop.sign_in(ANNA, PASSWORD).await.0, status, "{address}");
    }
    shop.router = router;
    assert_eq!(shop.sign_in(ANNA, PASSWORD).await.0, 422);
}

/// Everybody who gets through the proxy can guess here.
#[test]
fn guessing_is_expensive() {
    let endpoints = AccessControl.endpoints();
    let public = endpoints
        .iter()
        .filter(|one| one.access() == Access::Public);
    let public: Vec<_> = public
        .map(|one| {
            assert!(one.is_for_staff());
            format!("{:?} {} {}", one.method(), one.address(), one.cost())
        })
        .collect();
    let expected = [
        "Post /sessions 50",
        "Post /sessions/steps 50",
        "Delete /sessions 1",
        "Post /password-resets 50",
        "Put /password 50",
        "Get /me 1",
    ];
    assert_eq!(public, expected);
}

#[sqlx::test(migrations = false)]
async fn without_a_module_there_is_no_step(db: PgPool) {
    let shop = shop(&db).await;
    let body = json!({"continue": "x", "step": "phone_code", "answer": "123456"});
    let sent = shop.send(None, "POST", "admin/access/sessions/steps", body);
    assert_eq!(problem(&sent.await).0, "continue");
}
