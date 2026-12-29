//! The log of past runs, and the clean-up of every night. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ASK, REPORT, shop};

#[sqlx::test(migrations = false)]
async fn staff_see_how_a_run_went(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(ASK).await;
    shop.look().await;
    let run = shop.runs(ASK).await.remove(0);
    let waiting = (&run["state"], &run["began_at"], &run["attempts"]);
    assert_eq!(waiting, (&json!("waiting"), &Value::Null, &json!(0)));
    assert_eq!(run["by_hand"], false);

    // It fails 3 times.
    for attempt in 1..=2 {
        shop.sql("UPDATE kernel.job SET next_at = now()").await;
        assert_eq!(shop.work().await, 1);
        let again = shop.runs(ASK).await.remove(0);
        assert_eq!(
            (&again["state"], &again["ended_at"]),
            (&json!("waiting"), &Value::Null)
        );
        assert_eq!(again["attempts"], attempt);
        assert!(!again["reason"].as_str().unwrap().is_empty());
    }
    let began = shop.runs(ASK).await[0]["began_at"].clone();
    shop.sql("UPDATE kernel.job SET next_at = now()").await;
    assert_eq!(shop.work().await, 1);
    let failed = shop.runs(ASK).await.remove(0);
    assert_eq!(
        (&failed["state"], &failed["attempts"]),
        (&json!("failed"), &json!(3))
    );
    assert_eq!((&failed["began_at"], &failed["id"]), (&began, &run["id"]));
    assert_eq!(failed["planned_at"], run["planned_at"]);
    let ended = failed["ended_at"].as_str().unwrap();
    assert!(ended > began.as_str().unwrap());
    // Nothing is left in the table of jobs, and the schedule goes on.
    assert_eq!(shop.text("SELECT count(*) FROM kernel.job").await, "0");

    shop.due(ASK).await;
    shop.look().await;
    assert_eq!(shop.work().await, 1);
    shop.sql("CREATE TABLE public.answers (); UPDATE kernel.job SET next_at = now()")
        .await;
    assert_eq!(shop.work().await, 1);
    let runs = shop.runs(ASK).await;
    assert_eq!((runs.len(), &runs[0]["state"]), (2, &json!("done")));
    assert_eq!(runs[0]["attempts"], 2);
    assert!(runs[0]["reason"].is_string());
    let last = &shop.shown(ASK).await["last_run"];
    assert_eq!(last, &json!({"id": runs[0]["id"], "state": "done"}));
}

#[sqlx::test(migrations = false)]
async fn a_worker_that_stops_or_crashes_makes_no_second_run(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(REPORT).await;
    shop.look().await;
    let kinds = [(REPORT, 1)];
    let minute = Duration::from_secs(60);
    let id = shop.database.take_jobs(&kinds, minute).await.unwrap()[0].id;
    let run = shop.runs(REPORT).await.remove(0);
    assert_eq!(
        (&run["state"], &run["attempts"]),
        (&json!("running"), &json!(1))
    );
    assert_eq!(shop.database.give_back_job(id, 1).await, Ok(true));
    let run = shop.runs(REPORT).await.remove(0);
    assert_eq!(
        (&run["state"], &run["attempts"]),
        (&json!("waiting"), &json!(0))
    );
    // This worker crashes, and another one does it.
    shop.database
        .take_jobs(&kinds, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(shop.work().await, 1);
    let runs = shop.runs(REPORT).await;
    assert_eq!((runs.len(), &runs[0]["state"]), (1, &json!("done")));
    assert_eq!(runs[0]["attempts"], 2);
}

/// Somebody has restored an old backup, or removed the job by hand.
#[sqlx::test(migrations = false)]
async fn a_job_that_is_gone_does_not_stop_the_schedule(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(REPORT).await;
    shop.look().await;
    shop.sql("DELETE FROM kernel.job").await;
    shop.due(REPORT).await;
    shop.look().await;
    assert_eq!(shop.work().await, 1);
    let runs = shop.runs(REPORT).await;
    let states: Vec<_> = runs
        .iter()
        .map(|run| run["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["done", "failed"]);
    assert!(runs[1]["reason"].as_str().unwrap().contains("gone"));
}

#[sqlx::test(migrations = false)]
async fn the_log_has_filters_and_pages(db: PgPool) {
    let shop = shop(&db).await;
    shop.sql(
        "INSERT INTO schedule.run (name, job_id, by_hand, planned_at, state, ended_at)
         SELECT CASE WHEN n % 2 = 0 THEN 'a.even' ELSE 'a.odd' END, -n, false, now(),
             CASE WHEN n % 3 = 0 THEN 'failed' ELSE 'done' END, now()
         FROM generate_series(1, 12) n",
    )
    .await;
    let count = async |address: &str| {
        let (status, answer) = shop.get(address).await;
        assert_eq!(status, 200, "{answer}");
        answer["items"].as_array().unwrap().len()
    };
    assert_eq!(count("/runs").await, 12);
    assert_eq!(count("/runs?name=a.even").await, 6);
    assert_eq!(count("/runs?state=failed").await, 4);
    assert_eq!(count("/runs?state=failed&name=a.even").await, 2);
    assert_eq!(shop.get("/runs?state=lost").await.0, 422);
    let (_, first) = shop.get("/runs?limit=5").await;
    assert_eq!(first["items"][0]["id"], "12");
    let next = first["next"].as_str().unwrap();
    let (_, second) = shop.get(&format!("/runs?limit=5&after={next}")).await;
    assert_eq!(second["items"][0]["id"], "7");
}

/// What the platform removes by itself, and what it keeps.
#[sqlx::test(migrations = false)]
async fn old_records_go_every_night(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.sql(
        "INSERT INTO kernel.request (caller, key, fingerprint, saved_at)
             VALUES ('a', 'old', '', now() - interval '25 hours'), ('a', 'new', '', now() - interval '23 hours');
         INSERT INTO kernel.change (kind, record_id, action, saved_at)
             VALUES ('x.old', 1, 'a', now() - interval '8 days'), ('x.new', 1, 'a', now() - interval '6 days');
         INSERT INTO audit.entry (command, caller, result, changes, ended_at)
             VALUES ('x.old', 'a', 'saved', 0, now() - interval '366 days'), ('x.new', 'a', 'saved', 0, now() - interval '364 days');
         INSERT INTO schedule.run (name, job_id, by_hand, planned_at, state, ended_at)
             VALUES ('x.old', -1, false, now() - interval '31 days', 'done', now()),
                 ('x.new', -2, false, now() - interval '29 days', 'done', now());
         UPDATE schedule.schedule SET next_at = now() WHERE name LIKE 'schedule.%'",
    )
    .await;
    shop.look().await;
    assert_eq!(shop.work().await, 5);
    let left = "SELECT concat_ws(' ', (SELECT string_agg(key, ' ') FROM kernel.request),
         (SELECT string_agg(kind, ' ') FROM kernel.change WHERE kind LIKE 'x.%'),
         (SELECT string_agg(command, ' ') FROM audit.entry WHERE command LIKE 'x.%'),
         (SELECT string_agg(name, ' ') FROM schedule.run WHERE name LIKE 'x.%'),
         (SELECT count(*) FROM schedule.run WHERE name LIKE 'schedule.%' AND state = 'done'))";
    assert_eq!(shop.text(left).await, "new x.new x.new x.new 5");
}
