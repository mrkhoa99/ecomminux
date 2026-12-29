//! Measures SC-004. Run it with `cargo test --release -p access --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{ANNA, PASSWORD, session, shop};

const ROUNDS: usize = 1000;

/// A shop with a thousand staff members and a hundred thousand sign-ins.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn recognising_a_staff_member(db: PgPool) {
    let shop = shop(&db).await;
    let role = shop.role("Marketing", &["promotion.view"]).await;
    let (_, own) = shop.colleague(ANNA, &[role]).await;
    let key = shop.key(role).await;
    shop.sql(
        "INSERT INTO access.caller (kind, name) SELECT 'staff', 'Ben' FROM generate_series(1, 1000);
         INSERT INTO access.session (caller_id, fingerprint, expires_at)
         SELECT 1 + n % 1000, sha256(n::text::bytea), now() + interval '9 hours'
         FROM generate_series(1, 100000) n",
    )
    .await;
    shop.sql("VACUUM ANALYZE").await;
    // A public list has no caller to recognise. The same list with a permission has the app or the staff member.
    let mut times = [Vec::new(), Vec::new(), Vec::new()];
    let list = "admin/promotion/promotions";
    let cases = [
        (None, "catalog/open-channels/x"),
        (Some(&*key), list),
        (Some(&*own), list),
    ];
    for _ in 0..ROUNDS {
        for ((who, address), times) in cases.into_iter().zip(&mut times) {
            let begin = Instant::now();
            let answer = shop.send(who, "GET", address, Value::Null).await;
            times.push(begin.elapsed());
            assert_eq!(
                answer.0,
                if who.is_some() { 200 } else { 404 },
                "{answer:?}"
            );
        }
    }
    let [public, app, staff] = times.map(|mut times| {
        times.sort();
        times[ROUNDS / 2]
    });
    println!("public: {public:?}, an app: {app:?}, a staff member: {staff:?}");
    let begin = Instant::now();
    let mut answer = String::new();
    for _ in 0..200 {
        let caller = shop.database.caller_of(&own).await.unwrap();
        answer = caller.to_string();
    }
    let recognised = begin.elapsed() / 200;
    println!("recognising {answer}: {recognised:?}");
    let begin = Instant::now();
    for _ in 0..20 {
        session(shop.sign_in(ANNA, PASSWORD).await);
    }
    println!("a sign-in: {:?}", begin.elapsed() / 20);
    assert!(recognised < Duration::from_millis(1), "SC-004");
}
