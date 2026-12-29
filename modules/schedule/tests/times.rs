//! When jobs are added. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::job::{Job, Work};
use ecomminux_worker::Worker;
use schedule::api::Schedule;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ASK, Ask, BOTH, HOUR, REPORT, Report, registry, shop, shop_with, usual};
use tokio::sync::watch;

const JOBS: &str = "SELECT count(*) FROM kernel.job WHERE kind = 'office.report'";

/// SC-001.
#[sqlx::test(migrations = false)]
async fn many_workers_add_a_job_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.look().await;
    // A new one waits for its time.
    assert_eq!(shop.text(JOBS).await, "0");
    for round in 1..=10 {
        shop.due(REPORT).await;
        let mut workers = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let shop = Arc::clone(&shop);
            workers.spawn(async move { shop.look().await });
        }
        workers.join_all().await;
        // The days without a worker are not done again one by one.
        assert_eq!(shop.text(JOBS).await, "1");
        shop.work().await;
        assert_eq!(shop.runs(REPORT).await.len(), round);
    }
}

/// `next_at` is in the future, at this time in UTC, and not more than this far away.
async fn assert_next(shop: &support::Shop, name: &str, expected: &str, within: &str) {
    let sql = format!(
        "SELECT to_char(next_at AT TIME ZONE 'UTC', 'HH24:MI:SS ')
             || (next_at > now() AND next_at <= now() + interval '{within}')
         FROM schedule.schedule WHERE name = '{name}'"
    );
    assert_eq!(shop.text(&sql).await, format!("{expected} true"));
}

#[sqlx::test(migrations = false)]
async fn the_next_time_is_right(db: PgPool) {
    let first = shop(&db).await;
    first.look().await;
    assert_next(&first, REPORT, "04:30:00", "1 day").await;
    first.due(REPORT).await;
    first.look().await;
    assert_next(&first, REPORT, "04:30:00", "1 day").await;

    // Another version of the program has other times. A later one counts too.
    let report = Report { size: 7 };
    let later = vec![
        Schedule::daily(23, 59, &report, "Later"),
        Schedule::every(24 * HOUR, &Ask, "Seldom"),
    ];
    let second = shop_with(&db, later, BOTH).await;
    second.look().await;
    assert_next(&second, REPORT, "23:59:00", "1 day").await;
    assert_next(&second, ASK, "00:00:00", "1 day").await;
    let often = vec![Schedule::every(HOUR / 4, &report, "Often")];
    let third = shop_with(&db, often, BOTH).await;
    third.look().await;
    let soon = "SELECT next_at > now() AND next_at <= now() + interval '15 minutes'
             AND extract(minute FROM next_at)::int % 15 = 0 AND extract(second FROM next_at) = 0
         FROM schedule.schedule WHERE name = 'office.report'";
    assert_eq!(third.text(soon).await, "true");
    // The other one is not in the project any more.
    let before = third.text("SELECT count(*) FROM kernel.job").await;
    third.due(ASK).await;
    third.look().await;
    let after = third.text("SELECT count(*) FROM kernel.job").await;
    assert_eq!(before, after);
}

/// Another version of the program has another usual time, but staff have chosen their own.
#[sqlx::test(migrations = false)]
async fn a_time_of_staff_stays(db: PgPool) {
    let first = shop(&db).await;
    let body = json!({"enabled": true, "at": "06:15", "version": "1"});
    let address = format!("/schedules/{REPORT}");
    assert_eq!(first.send("PUT", &address, body).await.0, 200);
    let report = Report { size: 7 };
    let other = |schedule| shop_with(&db, vec![schedule], BOTH);
    let second = other(Schedule::daily(5, 0, &report, "Earlier")).await;
    second.look().await;
    assert_next(&second, REPORT, "06:15:00", "1 day").await;
    second.due(REPORT).await;
    second.look().await;
    assert_next(&second, REPORT, "06:15:00", "1 day").await;
    // Not a time of the day any more.
    let third = other(Schedule::every(24 * HOUR, &report, "At midnight")).await;
    third.look().await;
    assert_next(&third, REPORT, "00:00:00", "1 day").await;
    third.due(REPORT).await;
    third.look().await;
    assert_next(&third, REPORT, "00:00:00", "1 day").await;
}

/// SC-002: the pause after a failure ends when the next time comes.
#[sqlx::test(migrations = false)]
async fn a_failed_one_is_tried_at_its_next_time(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(ASK).await;
    shop.look().await;
    assert_eq!(shop.work().await, 1);
    let pause = "UPDATE kernel.job SET next_at = now() + interval '45 minutes'";
    shop.sql(pause).await;
    shop.look().await;
    assert_eq!(shop.work().await, 0);
    shop.due(ASK).await;
    shop.look().await;
    assert_eq!(shop.work().await, 1);
    shop.sql("CREATE TABLE public.answers ()").await;
    shop.due(ASK).await;
    shop.look().await;
    assert_eq!(shop.work().await, 1);
    let runs = shop.runs(ASK).await;
    assert_eq!(runs.len(), 1);
    assert_eq!(
        (&runs[0]["state"], &runs[0]["attempts"]),
        (&json!("done"), &json!(3))
    );
}

#[sqlx::test(migrations = false)]
async fn one_that_runs_gets_no_second(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(REPORT).await;
    shop.look().await;
    let minute = Duration::from_secs(60);
    let taken = shop.database.take_jobs(&[(REPORT, 1)], minute).await;
    let id = taken.unwrap()[0].id;
    shop.due(REPORT).await;
    shop.look().await;
    assert_eq!(shop.text(JOBS).await, "1");
    // It has its next time also without a job.
    assert_next(&shop, REPORT, "04:30:00", "1 day").await;
    assert_eq!(shop.database.end_job(id, 1).await, Ok(true));
    shop.due(REPORT).await;
    shop.look().await;
    assert_eq!(shop.text(JOBS).await, "1");
    assert_eq!(shop.runs(REPORT).await.len(), 2);
}

/// Every day of 4 years, in zones with all kinds of changes: exactly one moment, and in the right order.
#[sqlx::test(migrations = false)]
async fn each_day_has_exactly_one_moment(db: PgPool) {
    let shop = shop(&db).await;
    let sql = "WITH RECURSIVE moment (zone, day_time, at, days) AS (
             SELECT zone, day_time, schedule.next_daily('2025-01-01 00:00Z', day_time, zone), 1
             FROM unnest(ARRAY['UTC', 'Europe/Paris', 'America/New_York', 'Australia/Lord_Howe', 'Asia/Kathmandu', 'Pacific/Kiritimati']) zone,
                 unnest(ARRAY['00:00', '01:45', '02:30', '23:59']::time[]) day_time
             UNION ALL
             SELECT zone, day_time, schedule.next_daily(at, day_time, zone), days + 1
             FROM moment WHERE days < 1461
         )
         SELECT count(*) || ' ' || count(DISTINCT (zone, day_time, (at AT TIME ZONE zone)::date)) || ' '
             || count(*) FILTER (WHERE (at AT TIME ZONE zone)::time <> day_time
                 AND (at AT TIME ZONE zone)::time - day_time NOT IN ('1 hour', '30 minutes'))
         FROM moment";
    assert_eq!(shop.text(sql).await, "35064 35064 0");
    // In spring, 2:30 does not exist in Paris. In autumn, it is there twice.
    for (after, expected) in [
        ("2026-03-28 12:00Z", "2026-03-29 01:30"),
        ("2026-03-29 01:30Z", "2026-03-30 00:30"),
        ("2026-10-24 12:00Z", "2026-10-25 01:30"),
        ("2026-10-25 01:30Z", "2026-10-26 01:30"),
    ] {
        let sql = format!(
            "SELECT to_char(schedule.next_daily('{after}', '02:30', 'Europe/Paris') AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI')"
        );
        assert_eq!(shop.text(&sql).await, expected, "{after}");
    }
}

/// With a real worker, from the schedule to the end of the job.
#[sqlx::test(migrations = false)]
async fn a_worker_adds_and_runs_it(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    shop.due(REPORT).await;
    let (stop, stopped) = watch::channel(false);
    let worker = Worker::new(shop.database.clone(), &shop.registry);
    let task = tokio::spawn(async move { worker.run(stopped).await });
    let mut state = json!(null);
    for _ in 0..100 {
        state = shop.shown(REPORT).await["last_run"]["state"].clone();
        if state == "done" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(state, "done");
    stop.send_replace(true);
    task.await.unwrap();
}

#[derive(Serialize, Deserialize)]
struct Unlisted;

impl Job for Unlisted {
    const NAME: &'static str = "office.unlisted";
    async fn run(&self, _: &Work) -> Result<(), CommandError> {
        Ok(())
    }
}

#[test]
fn a_wrong_schedule_stops_the_start() {
    let report = Report { size: 7 };
    let every = |time| vec![Schedule::every(time, &report, "Report")];
    let daily = |hour, minute| vec![Schedule::daily(hour, minute, &report, "Report")];
    let minute = Duration::from_secs(60);
    for right in [
        usual(),
        every(minute),
        every(366 * 24 * HOUR),
        daily(0, 0),
        daily(23, 59),
    ] {
        registry(right).unwrap();
    }
    for (wrong, expected) in [
        ([usual(), usual()].concat(), "added twice"),
        (
            vec![Schedule::daily(0, 0, &Unlisted, "Report")],
            "lists this job",
        ),
        (every(minute - Duration::from_secs(1)), "from one minute"),
        (every(minute + Duration::from_millis(1)), "whole seconds"),
        (every(367 * 24 * HOUR), "366 days"),
        (daily(24, 0), "0:00 to 23:59"),
        (daily(0, 60), "0:00 to 23:59"),
        (vec![Schedule::daily(0, 0, &report, " ")], "description"),
    ] {
        let message = registry(wrong).map(|_| ()).unwrap_err();
        assert!(message.contains(expected), "{message}");
        assert!(message.contains("office."), "{message}");
    }
}
