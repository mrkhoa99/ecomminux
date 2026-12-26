//! Followers on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use sqlx::postgres::PgPool;
use support::{ChangeItem, Project, Running, TEST, project};
use tokio::time::sleep;

/// How many items differ from their copies.
const DIFFERENT: &str = "SELECT count(*) FROM shop.item i FULL JOIN shop.copy c USING (id)
    WHERE lower(i.name) IS DISTINCT FROM c.name";
const COPIES: &str = "SELECT count(*) FROM shop.copy";
const FOLLOWING: &str = "SELECT count(*) FROM kernel.reader
    WHERE name = 'shop.names' AND state = 'following'";

async fn change(project: &Project, change: ChangeItem) -> i64 {
    project.database.execute(&TEST, &change).await.unwrap()
}

#[sqlx::test]
async fn a_follower_builds_and_then_follows(db: PgPool) {
    let project = project(&db).await;
    // Not in the change log, as after a restored backup.
    project
        .sql("INSERT INTO shop.item (name) SELECT 'Item ' || n FROM generate_series(1, 1000) n")
        .await;
    let worker = Running::start(project.worker());
    project.wait_for(COPIES, 1000).await;
    project.wait_for(FOLLOWING, 1).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
    let id = change(&project, ChangeItem::Add("New")).await;
    let waited = project.wait_for(COPIES, 1001).await;
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    change(&project, ChangeItem::Rename(id, "Newer")).await;
    change(&project, ChangeItem::Remove(1)).await;
    project.wait_for(DIFFERENT, 0).await;
    project.wait_for(COPIES, 1000).await;

    // It has missed changes, for example because it did not run for a week.
    worker.stop().await;
    change(&project, ChangeItem::Remove(2)).await;
    project
        .sql("DELETE FROM kernel.change; UPDATE kernel.reader SET state = 'must_rebuild'")
        .await;
    let _worker = Running::start(project.worker());
    project.wait_for(DIFFERENT, 0).await;
}

#[sqlx::test]
async fn another_worker_takes_over(db: PgPool) {
    let project = project(&db).await;
    let mut old = Running::start(project.worker());
    project.wait_for(FOLLOWING, 1).await;
    for round in 0..4 {
        let new = Running::start(project.worker());
        for _ in 0..5 {
            change(&project, ChangeItem::Add("Name")).await;
        }
        if round % 2 == 0 {
            old.stop().await;
        } else {
            drop(old); // As if it crashed.
        }
        change(&project, ChangeItem::Add("Later")).await;
        let waited = project.wait_for(DIFFERENT, 0).await;
        assert!(waited < Duration::from_secs(7), "{waited:?}");
        old = new;
    }
    assert_eq!(project.number(COPIES).await, 24);
    // Each change counts once: nothing was built again.
    let updates = "SELECT sum(ids)::bigint FROM shop.update_count";
    assert_eq!(project.number(updates).await, 24);
}

#[sqlx::test]
async fn a_failing_follower_goes_on_later(db: PgPool) {
    let project = project(&db).await;
    let _worker = Running::start(project.worker());
    project.wait_for(FOLLOWING, 1).await;
    for how in ["'error'", "'panic'"] {
        let sql = format!("INSERT INTO shop.broken VALUES ({how})");
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&db)
            .await
            .unwrap();
        change(&project, ChangeItem::Add("One")).await;
        change(&project, ChangeItem::Add("Two")).await;
        // Jobs run as before.
        sqlx::raw_sql("TRUNCATE shop.result")
            .execute(&db)
            .await
            .unwrap();
        project.quick("a", 0).await;
        let results = "SELECT count(*) FROM shop.result";
        let waited = project.wait_for(results, 1).await;
        assert!(waited < Duration::from_secs(2), "{waited:?}");
        // Long enough for its first attempt.
        sleep(Duration::from_millis(1500)).await;
        assert_eq!(project.number(DIFFERENT).await, 2);
        project.sql("TRUNCATE shop.broken").await;
        project.wait_for(DIFFERENT, 0).await;
    }
    let updates = "SELECT sum(ids)::bigint FROM shop.update_count";
    assert_eq!(project.number(updates).await, 4);
}
