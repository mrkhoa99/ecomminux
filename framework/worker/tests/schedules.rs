//! Jobs at a fixed time. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::job::{Job, JobKind, Schedule, Work};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::project;
use tokio::sync::watch;

#[derive(Serialize, Deserialize)]
struct Report {
    size: u32,
}

impl Job for Report {
    const NAME: &'static str = "office.report";
    const ATTEMPTS: u32 = 1;
    async fn run(&self, _: &Work) -> Result<(), CommandError> {
        assert_eq!(self.size, 7);
        Ok(())
    }
}

struct Office;

impl Module for Office {
    fn name(&self) -> &'static str {
        "office"
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<Report>()]
    }
    fn schedules(&self) -> Vec<Schedule> {
        vec![Schedule::daily(4, 30, &Report { size: 7 })]
    }
}

async fn office(db: &PgPool) -> (Registry, Database) {
    let registry = Registry::new(vec![Box::new(Office)]).unwrap();
    let options = (*db.connect_options()).clone();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new(options, &registry);
    (registry, database)
}

async fn text(db: &PgPool, sql: &str) -> String {
    let sql = AssertSqlSafe(sql.to_owned());
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

async fn run(db: &PgPool, sql: &str) {
    let sql = AssertSqlSafe(sql.to_owned());
    sqlx::raw_sql(sql).execute(db).await.unwrap();
}

const JOBS: &str = "SELECT count(*)::text FROM kernel.job WHERE kind = 'office.report'";
/// The time has come. With an interval, it was some time ago.
const DUE: &str =
    "UPDATE kernel.schedule SET next_at = now() - interval '3 days' WHERE kind = 'office.report'";

/// SC-001.
#[sqlx::test]
async fn many_workers_add_a_job_once(db: PgPool) {
    let (registry, database) = office(&db).await;
    let begin = async || {
        database
            .begin_schedules(registry.schedules())
            .await
            .unwrap()
    };
    begin().await;
    let schedules: Arc<[Schedule]> = registry.schedules().into();
    // A new one waits for its time.
    assert_eq!(database.add_scheduled_jobs(&schedules).await, Ok(0));
    for round in 1..=10 {
        run(&db, DUE).await;
        run(&db, "UPDATE kernel.job SET state = 'given_up'").await;
        let mut workers = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let (database, schedules) = (database.clone(), Arc::clone(&schedules));
            workers.spawn(async move { database.add_scheduled_jobs(&schedules).await.unwrap() });
        }
        // The days without a worker are not done again one by one.
        assert_eq!(workers.join_all().await.iter().sum::<u64>(), 1);
        assert_eq!(text(&db, JOBS).await, round.to_string());
        begin().await;
    }
}

#[sqlx::test]
async fn the_next_time_is_right(db: PgPool) {
    let (registry, database) = office(&db).await;
    let next = "SELECT to_char(next_at AT TIME ZONE 'UTC', 'HH24:MI:SS ')
             || (next_at > now() AND next_at <= now() + interval '1 day')
         FROM kernel.schedule WHERE kind = 'office.report'";
    database
        .begin_schedules(registry.schedules())
        .await
        .unwrap();
    assert_eq!(text(&db, next).await, "04:30:00 true");
    run(&db, DUE).await;
    let added = database.add_scheduled_jobs(registry.schedules()).await;
    assert_eq!(added, Ok(1));
    assert_eq!(text(&db, next).await, "04:30:00 true");
    // Another version of the program has it every quarter of an hour, and then once a day again.
    let quarter = Duration::from_secs(15 * 60);
    let often = [Schedule::every(quarter, &Report { size: 7 })];
    database.begin_schedules(&often).await.unwrap();
    let soon = "SELECT (next_at > now() AND next_at <= now() + interval '15 minutes'
             AND extract(minute FROM next_at)::int % 15 = 0 AND extract(second FROM next_at) = 0)::text
         FROM kernel.schedule WHERE kind = 'office.report'";
    assert_eq!(text(&db, soon).await, "true");
    database
        .begin_schedules(registry.schedules())
        .await
        .unwrap();
    assert_eq!(text(&db, soon).await, "true");
    // Its module is not in the project any more.
    run(
        &db,
        "INSERT INTO kernel.schedule VALUES ('gone.report', now())",
    )
    .await;
    assert_eq!(
        database.add_scheduled_jobs(registry.schedules()).await,
        Ok(0)
    );
    let status = database.schedules().await.unwrap();
    let kinds: Vec<_> = status.iter().map(|one| one.kind.as_str()).collect();
    let expected = [
        "kernel.remove_old_audit",
        "kernel.remove_old_changes",
        "kernel.remove_old_requests",
        "kernel.remove_unused_files",
        "office.report",
    ];
    assert_eq!(kinds, expected);
}

#[sqlx::test]
async fn one_that_has_not_ended_gets_no_second(db: PgPool) {
    let (registry, database) = office(&db).await;
    let schedules = registry.schedules();
    database.begin_schedules(schedules).await.unwrap();
    for (state, added) in [("waiting", 0), ("running", 0), ("given_up", 1)] {
        run(&db, "DELETE FROM kernel.job").await;
        let old = format!(
            "INSERT INTO kernel.job (kind, input, state) VALUES ('office.report', '{{}}', '{state}')"
        );
        run(&db, &old).await;
        run(&db, DUE).await;
        let result = database.add_scheduled_jobs(schedules).await;
        assert_eq!(result, Ok(added), "{state}");
        // It has its next time also without a job.
        assert_eq!(database.add_scheduled_jobs(schedules).await, Ok(0));
    }
}

/// With a real worker, from the schedule to the end of the job.
#[sqlx::test]
async fn a_worker_adds_and_runs_it(db: PgPool) {
    let (registry, database) = office(&db).await;
    database
        .begin_schedules(registry.schedules())
        .await
        .unwrap();
    run(&db, DUE).await;
    let (stop, stopped) = watch::channel(false);
    let worker = Worker::new(database, &registry);
    let task = tokio::spawn(async move { worker.run(stopped).await });
    let done = "SELECT (NOT EXISTS (SELECT FROM kernel.job) AND bool_and(next_at > now()))::text
         || (SELECT last_value FROM kernel.job_id_seq) FROM kernel.schedule";
    for _ in 0..100 {
        if text(&db, done).await == "true1" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(text(&db, done).await, "true1");
    stop.send_replace(true);
    task.await.unwrap();
}

/// What the platform removes by itself, and what it keeps.
#[sqlx::test]
async fn old_records_go_every_night(db: PgPool) {
    let project = project(&db).await;
    let database = &project.database;
    let schedules = project.registry.schedules();
    database.begin_schedules(schedules).await.unwrap();
    run(
        &db,
        "INSERT INTO kernel.request (caller, key, fingerprint, saved_at)
             VALUES ('a', 'old', '', now() - interval '25 hours'), ('a', 'new', '', now() - interval '23 hours');
         INSERT INTO kernel.change (kind, record_id, action, saved_at)
             VALUES ('x.old', 1, 'a', now() - interval '8 days'), ('x.new', 1, 'a', now() - interval '6 days');
         INSERT INTO kernel.audit (command, caller, result, changes, ended_at)
             VALUES ('x.old', 'a', 'saved', 0, now() - interval '366 days'), ('x.new', 'a', 'saved', 0, now() - interval '364 days');",
    )
    .await;
    run(&db, "UPDATE kernel.schedule SET next_at = now()").await;
    assert_eq!(database.add_scheduled_jobs(schedules).await, Ok(4));
    assert_eq!(project.worker().run_waiting_jobs().await, 4);
    let left = "SELECT (SELECT string_agg(key, ' ') FROM kernel.request) || ' '
         || (SELECT string_agg(kind, ' ') FROM kernel.change WHERE kind LIKE 'x.%') || ' '
         || (SELECT string_agg(command, ' ') FROM kernel.audit WHERE command LIKE 'x.%') || ' '
         || (SELECT count(*) FROM kernel.job)";
    assert_eq!(text(&db, left).await, "new x.new x.new 0");
}
