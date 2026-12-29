//! Measures SC-005. Run it with `cargo test --release -p customer --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{PASSWORD, session, shop};

const ROUNDS: usize = 1000;

/// A shop with a million accounts and two million sessions.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn recognising_a_customer(db: PgPool) {
    let shop = shop(&db).await;
    let own = session(shop.register("anna@example.com").await);
    shop.sql(
        "INSERT INTO customer.account (email, name, password)
         SELECT n || '@example.org', 'Ben', 'x' FROM generate_series(1, 1000000) n;
         INSERT INTO customer.session (customer_id, fingerprint, expires_at)
         SELECT n % 1000000, sha256(n::text::bytea), now() + interval '9 days'
         FROM generate_series(1, 2000000) n",
    )
    .await;
    // PostgreSQL does this by itself after a while.
    shop.sql("VACUUM ANALYZE").await;
    // The same cart request as a guest and as a customer.
    let mut times = [Vec::new(), Vec::new()];
    for _ in 0..ROUNDS {
        for (who, times) in [None, Some(&*own)].into_iter().zip(&mut times) {
            let begin = Instant::now();
            let answer = shop
                .send(who, "GET", "cart/channels/web", Value::Null)
                .await;
            times.push(begin.elapsed());
            assert_eq!(answer.0, 200);
        }
    }
    let [guest, customer] = times.map(|mut times| {
        times.sort();
        times[ROUNDS / 2]
    });
    println!("a guest: {guest:?}, a customer: {customer:?}");
    let begin = Instant::now();
    for _ in 0..20 {
        session(shop.sign_in("anna@example.com", PASSWORD).await);
    }
    println!("a sign-in: {:?}", begin.elapsed() / 20);
    assert!(customer < guest + Duration::from_millis(1), "SC-005");
}
