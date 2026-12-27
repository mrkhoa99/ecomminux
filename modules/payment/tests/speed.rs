//! Measures SC-003. Run it with `cargo test --release -p payment --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use sqlx::postgres::PgPool;
use support::{new, shop};

/// A bank that answers at once, and a shop with a million old payments.
#[sqlx::test]
#[ignore = "a measurement"]
async fn the_time_of_the_shop(db: PgPool) {
    let shop = shop(&db).await;
    shop.sql(
        "INSERT INTO payment.payment (purpose, market_id, provider, test, minor, currency, state, reference, reason)
         SELECT 'old/' || n, 1, 'bank', false, n, 'EUR',
             CASE n % 10 WHEN 0 THEN 'declined' ELSE 'approved' END, 'old-' || n,
             CASE n % 10 WHEN 0 THEN 'declined' END
         FROM generate_series(1, 1000000) n;
         ANALYZE payment.payment;",
    )
    .await;
    let (mut starts, mut times) = (Vec::new(), Vec::new());
    for round in 0..1000 {
        let begin = Instant::now();
        let id = shop.buy(new(&format!("a/{round}"), "ok")).await.unwrap();
        starts.push(begin.elapsed());
        let begin = Instant::now();
        assert_eq!(shop.state(id).await, "approved");
        times.push(begin.elapsed());
    }
    starts.sort();
    times.sort();
    println!("start: middle {:?}, 99% {:?}", starts[500], starts[990]);
    println!("settle: middle {:?}, 99% {:?}", times[500], times[990]);
    assert!(times[990] < Duration::from_millis(25), "SC-003");
}
