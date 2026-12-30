//! An operator sees attacks on staff in the log. This test has its own file, because `tracing` shares settings between
//! the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use access::api::{SignInStep, add_step};
use axum::Extension;
use axum::extract::ConnectInfo;
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, PASSWORD, Shop, problem, session, shop, shop_with};
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::filter::LevelFilter;

const ADDRESS: &str = "203.0.113.5";
const PRIVATE: [&str; 5] = [ADDRESS, "anna@", "nobody", "example.com", "guessed"];
const BLOCKED: &str =
    "a staff member is blocked for 15 minutes after 10 wrong passwords or codes staff=2";
const MANY: &str = "one sender enters wrong passwords for many accounts";

/// Collects the log.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// The warnings since the last time.
    fn warnings(&self) -> Vec<String> {
        let bytes = std::mem::take(&mut *self.0.lock().unwrap());
        let text = String::from_utf8(bytes).unwrap();
        for private in PRIVATE {
            assert!(!text.contains(private), "{private} is in the log: {text}");
        }
        let lines = text.lines().filter(|line| line.contains(" WARN "));
        lines.map(str::to_owned).collect()
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn collect() -> (Log, DefaultGuard) {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(LevelFilter::INFO)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (log, tracing::subscriber::set_default(subscriber))
}

fn from(shop: &mut Shop, address: &str) {
    let peer = SocketAddr::new(address.parse().unwrap(), 1234);
    shop.router = shop.limited.clone().layer(Extension(ConnectInfo(peer)));
}

#[sqlx::test(migrations = false)]
async fn a_blocked_staff_member_is_in_the_log_once(db: PgPool) {
    let mut shop = shop(&db).await;
    assert_eq!(shop.colleague(ANNA, &[]).await.0, 2);
    from(&mut shop, ADDRESS);
    let (log, _guard) = collect();
    for _ in 0..9 {
        assert_eq!(problem(&shop.sign_in(ANNA, "guessed").await).1, "wrong");
    }
    // Everybody mistypes, and signing in begins the count again.
    session(shop.sign_in(ANNA, PASSWORD).await);
    for _ in 0..9 {
        shop.sign_in(ANNA, "guessed").await;
    }
    assert_eq!(log.warnings(), [""; 0]);
    shop.sign_in(ANNA, "guessed").await;
    let warnings = log.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(BLOCKED), "{warnings:?}");
    // With it, the operator finds the sender in the log of the proxy.
    assert!(warnings[0].contains("request{id="), "{warnings:?}");
    for _ in 0..5 {
        assert_eq!(problem(&shop.sign_in(ANNA, "guessed").await).1, "blocked");
    }
    assert_eq!(log.warnings(), [""; 0]);
    // The next attack is a new one.
    shop.sql("UPDATE access.login SET failed_at = now() - interval '15 minutes'")
        .await;
    for _ in 0..10 {
        shop.sign_in(ANNA, "guessed").await;
    }
    assert_eq!(log.warnings().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn one_sender_with_many_accounts_is_in_the_log_once(db: PgPool) {
    let mut shop = shop(&db).await;
    from(&mut shop, ADDRESS);
    let (log, _guard) = collect();
    for number in 0..19 {
        let email = format!("nobody{number}@example.com");
        // Again and again for the same account is something else.
        for _ in 0..2 {
            shop.sign_in(&email, "guessed").await;
        }
    }
    from(&mut shop, "203.0.113.6");
    shop.sign_in("nobody19@example.com", "guessed").await;
    assert_eq!(log.warnings(), [""; 0]);
    from(&mut shop, ADDRESS);
    shop.sign_in("nobody19@example.com", "guessed").await;
    let warnings = log.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(MANY) && warnings[0].contains("request{id="));
    shop.sign_in("nobody20@example.com", "guessed").await;
    assert_eq!(log.warnings(), [""; 0]);
}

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
        Box::pin(async move { Ok(answer == "123456") })
    }
}

/// An answer counts before it is checked, so the tenth one can be right.
#[sqlx::test(migrations = false)]
async fn only_a_wrong_tenth_code_blocks(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Phone)]).await;
    shop.colleague_with_step(ANNA).await;
    let (log, _guard) = collect();
    for (last, warnings) in [("123456", 0), ("guessed", 1)] {
        let open = shop.sign_in(ANNA, PASSWORD).await.1;
        for answer in ["guessed"; 9].into_iter().chain([last]) {
            let body =
                json!({"continue": open["continue"], "step": "phone_code", "answer": answer});
            shop.send(None, "POST", "admin/access/sessions/steps", body)
                .await;
        }
        assert_eq!(log.warnings().len(), warnings, "{last}");
    }
}
