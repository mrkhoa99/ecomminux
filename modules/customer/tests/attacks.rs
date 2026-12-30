//! An operator sees attacks on customers in the log. This test has its own file, because `tracing` shares settings between
//! the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Extension;
use axum::extract::ConnectInfo;
use sqlx::postgres::PgPool;
use support::{Shop, mistake, session, shop};
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::filter::LevelFilter;

const ADDRESS: &str = "203.0.113.5";
const PRIVATE: [&str; 5] = [ADDRESS, "anna@", "nobody", "example.com", "guessed"];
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

/// Accounts that are there, that are blocked, and that are not there all count.
#[sqlx::test(migrations = false)]
async fn one_sender_with_many_accounts_is_in_the_log_once(db: PgPool) {
    let mut shop = shop(&db).await;
    for name in ["anna", "bob"] {
        session(shop.register(&format!("{name}@example.com")).await);
    }
    from(&mut shop, "203.0.113.6");
    for _ in 0..10 {
        shop.sign_in("bob@example.com", "guessed").await;
    }
    from(&mut shop, ADDRESS);
    let (log, _guard) = collect();
    let blocked = shop.sign_in("bob@example.com", "guessed").await;
    assert_eq!(mistake(&blocked), "password blocked");
    shop.sign_in("anna@example.com", "guessed").await;
    for number in 0..17 {
        shop.sign_in(&format!("nobody{number}@example.com"), "guessed")
            .await;
    }
    // The right password is no guess.
    session(shop.sign_in("anna@example.com", support::PASSWORD).await);
    assert_eq!(log.warnings(), [""; 0]);
    shop.sign_in("nobody17@example.com", "guessed").await;
    let warnings = log.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(MANY) && warnings[0].contains("request{id="));
}
