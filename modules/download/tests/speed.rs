//! Measures SC-003. Run it with `cargo test --release -p download --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, ready};

/// An order with 20 products, in a shop with a million old downloads.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_download_starts(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let mut goods = Vec::new();
    let mut files = Vec::new();
    for number in 0..20 {
        let limits = json!({"downloads": 1000, "days": 30});
        let (book, file) = ready.book(&format!("SKU-{number}"), &["x"], limits).await;
        goods.push(book);
        files.extend(file);
    }
    let goods: Vec<_> = goods.iter().map(|one| (&**one, 1)).collect();
    let order = ready.buy(ANNA, &goods, "test").await;
    ready
        .sql(
            "INSERT INTO download.start (order_id, file_id, owner, open_until)
             SELECT 1000000 + n / 10, 1 + n % 20, 'visitor:' || n, clock_timestamp() + interval '1 day'
             FROM generate_series(1, 1000000) n",
        )
        .await;
    // PostgreSQL does this by itself after a while.
    ready.sql("VACUUM ANALYZE").await;
    let (mut starts, mut reads) = (Vec::new(), Vec::new());
    for round in 0..200 {
        let file = &files[round % 20];
        let begin = Instant::now();
        let (status, answer) = ready.start(ANNA, &order, file).await;
        starts.push(begin.elapsed());
        assert_eq!(status, 200, "{answer}");
        let address = answer["address"].as_str().unwrap();
        let begin = Instant::now();
        let read = ready.read(("Visitor", ANNA), address, None).await;
        reads.push(begin.elapsed());
        assert_eq!(read, (200, "x".to_owned()));
        if round % 20 == 19 {
            let over =
                "UPDATE download.start SET open_until = clock_timestamp() WHERE order_id < 1000000";
            ready.sql(over).await;
        }
    }
    assert_eq!(ready.started().await, 1_000_200);
    for (what, times) in [("start", &mut starts), ("read", &mut reads)] {
        times.sort();
        println!("{what}: middle {:?}, 99% {:?}", times[100], times[197]);
        assert!(times[197] < Duration::from_millis(50), "SC-003");
    }
}
