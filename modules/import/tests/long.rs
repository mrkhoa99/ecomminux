//! An import that takes longer than one part of it. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod office;
mod support;

use office::Office;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ALL, file, shop_and_more};

/// It takes more than a minute, because a part does.
#[sqlx::test(migrations = false)]
async fn a_long_import_goes_on_in_another_job(db: PgPool) {
    let shop = shop_and_more(&db, ALL, || vec![Box::new(Office)]).await;
    // Four lines run at the same time, so a group needs 7.5 seconds.
    let mut lines: Vec<_> = (0..899)
        .map(|n| json!({"key": n.to_string(), "wait": 300}))
        .collect();
    // This one ran in the first part.
    lines.push(json!({"key": "5"}));
    let file = shop.upload(file(&lines)).await;
    let id = shop
        .start_with(json!({"load": "office.a", "file": file}))
        .await;
    let jobs = shop.worker().run_waiting_jobs().await;
    assert_eq!(jobs, 2, "{}", shop.import(&id).await);
    assert_eq!(shop.result(&id).await, ("done".to_owned(), [899, 0, 0, 1]));
    assert_eq!(shop.refused(&id).await[0]["code"], "repeated_key");
}
