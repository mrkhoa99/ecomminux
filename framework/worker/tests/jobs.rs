//! Jobs on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::job::{Failure, JobStatus};
use sqlx::postgres::PgPool;
use support::{Add, AddLater, Beat, Forgotten, How, Make, Quick, Running, Save, TEST, project};
use tokio::time::sleep;

const JOBS: &str = "SELECT count(*) FROM kernel.job";
const RESULTS: &str = "SELECT count(*) FROM shop.result";
const ATTEMPTS: &str = "SELECT count(*) FROM shop.attempt";
const RUNNING: &str = "SELECT count(*) FROM kernel.job WHERE state = 'running'";
const KEEP: Duration = Duration::from_secs(60);

#[derive(Debug, sqlx::FromRow)]
struct Row {
    state: String,
    attempts: i32,
    /// Seconds until the next attempt.
    pause: f64,
    error: Option<String>,
}

async fn row(db: &PgPool, id: i64) -> Row {
    let sql = "SELECT state, attempts, error,
            extract(epoch FROM next_at - clock_timestamp())::float8 AS pause
        FROM kernel.job WHERE id = $1";
    sqlx::query_as(sql).bind(id).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn a_job_is_saved_with_its_command(db: PgPool) {
    let project = project(&db).await;
    let worker = project.worker();
    let make = |name: &str, how| Make {
        name: name.to_owned(),
        how,
    };
    let jobs = vec![make("a", How::Finish), make("b", How::End)];
    let failing = Add {
        jobs: jobs.clone(),
        fail: true,
    };
    project.database.execute(&TEST, &failing).await.unwrap_err();
    assert_eq!(project.number(JOBS).await, 0);
    assert_eq!(worker.run_waiting_jobs().await, 0);

    let ids = project.add(jobs).await;
    assert!(ids[0] < ids[1]);
    assert_eq!(project.number(JOBS).await, 2);
    assert_eq!(worker.run_waiting_jobs().await, 2);
    assert_eq!(project.results().await, ["a", "b"]);
    assert_eq!(project.number(JOBS).await, 0);
    let audit = "SELECT count(*) FROM kernel.audit
        WHERE command = 'shop.save' AND caller = 'system shop.make'";
    assert_eq!(project.number(audit).await, 2);
}

#[sqlx::test]
async fn a_job_can_begin_later(db: PgPool) {
    let project = project(&db).await;
    let worker = project.worker();
    let later = AddLater(Duration::from_secs(90));
    let id = project.database.execute(&TEST, &later).await.unwrap();
    let pause = row(&db, id).await.pause;
    assert!((85.0..=90.0).contains(&pause), "{pause}");
    assert_eq!(worker.run_waiting_jobs().await, 0, "too early");
    project.sql("UPDATE kernel.job SET next_at = now()").await;
    assert_eq!(worker.run_waiting_jobs().await, 1);
    assert_eq!(project.results().await, ["later"]);
}

#[sqlx::test]
async fn a_wrong_job_stops_its_command(db: PgPool) {
    let project = project(&db).await;
    let text = |error: CommandError| format!("{error:?}");
    let forgotten = Add {
        jobs: vec![Forgotten],
        fail: false,
    };
    let error = project.database.execute(&TEST, &forgotten).await;
    let error = text(error.unwrap_err());
    assert!(
        error.contains("shop.forgotten: no module of the project lists it"),
        "{error}"
    );
    let large = Quick {
        name: "x".repeat(64 * 1024),
        wait_ms: 0,
    };
    let large = Add {
        jobs: vec![large],
        fail: false,
    };
    let error = project.database.execute(&TEST, &large).await;
    let error = text(error.unwrap_err());
    assert!(error.contains("larger than 64 KB"), "{error}");
}

#[sqlx::test]
async fn a_failed_job_is_tried_again(db: PgPool) {
    let project = project(&db).await;
    let worker = project.worker();
    let id = project.make("a", How::FailTwice).await;
    for (attempts, pause) in [(1, 10.0), (2, 20.0)] {
        assert_eq!(worker.run_waiting_jobs().await, 1);
        let row = row(&db, id).await;
        assert_eq!((&*row.state, row.attempts), ("waiting", attempts));
        assert!(
            row.pause > pause - 1.0 && row.pause <= pause * 1.2,
            "{row:?}"
        );
        let error = row.error.unwrap();
        assert_eq!(
            error,
            "a service outside the shop did not answer, try again later"
        );
        assert_eq!(worker.run_waiting_jobs().await, 0, "too early");
        project.sql("UPDATE kernel.job SET next_at = now()").await;
    }
    assert_eq!(worker.run_waiting_jobs().await, 1);
    assert_eq!(project.results().await, ["a"]);
    assert_eq!(project.number(JOBS).await, 0);
}

#[sqlx::test]
async fn a_hopeless_job_is_given_up(db: PgPool) {
    let project = project(&db).await;
    let worker = project.worker();
    let old = project.quick("secret", 0).await;
    project
        .sql("UPDATE kernel.job SET input = '{\"old\": \"secret\"}'")
        .await;
    let cases = [
        (
            How::Outside,
            3,
            "a service outside the shop did not answer, try again later",
        ),
        (How::Internal, 3, "internal error: a mistake"),
        (How::Panic, 3, "internal error: a panic ended the job"),
        (How::Forever, 3, "it took too long, try again later"),
        (How::Invalid, 1, "the input is not valid: name wrong"),
        (How::NotFound, 1, "photo not found"),
    ];
    let mut expected = vec![(old, 1, "the input is not valid: job unreadable")];
    for (how, attempts, reason) in cases {
        expected.push((project.make("secret", how).await, attempts, reason));
    }
    for _ in 0..4 {
        worker.run_waiting_jobs().await;
        project.sql("UPDATE kernel.job SET next_at = now()").await;
    }
    let jobs = project.database.given_up_jobs(100).await.unwrap();
    let found = jobs.iter().map(|job| (job.id, job.attempts, &*job.reason));
    assert_eq!(found.collect::<Vec<_>>(), expected);
    assert_eq!(project.number(JOBS).await, 7);
    assert_eq!(project.number(RESULTS).await, 0);
}

#[sqlx::test]
async fn operators_look_after_jobs(db: PgPool) {
    let project = project(&db).await;
    let database = &project.database;
    let status = |kind: &str, listed, waiting, running, given_up| JobStatus {
        kind: kind.to_owned(),
        listed,
        waiting,
        running,
        given_up,
        oldest_seconds: None,
    };
    let nothing = [
        status("shop.beat", true, 0, 0, 0),
        status("shop.make", true, 0, 0, 0),
        status("shop.quick", true, 0, 0, 0),
    ];
    // The platform has its own, see `schedules.rs`.
    let jobs = async || {
        let mut all = database.jobs().await.unwrap();
        all.retain(|status| !status.kind.starts_with("kernel."));
        all
    };
    assert_eq!(jobs().await, nothing);

    let mut ids = Vec::new();
    for _ in 0..4 {
        ids.push(project.make("a", How::NotFound).await);
    }
    project.worker().run_waiting_jobs().await;
    project.quick("a", 0).await;
    let taken = database
        .take_jobs(&[("shop.quick", 5)], KEEP)
        .await
        .unwrap();
    assert_eq!(taken.len(), 1);
    project.quick("b", 0).await;
    project
        .sql(
            "INSERT INTO kernel.job (kind, input, added_at)
             VALUES ('gone.job', '1', now() - interval '1 hour')",
        )
        .await;
    let mut all = jobs().await;
    let ages: Vec<_> = all
        .iter_mut()
        .map(|status| status.oldest_seconds.take())
        .collect();
    assert!(
        ages[0] == Some(3600) && ages[2].is_none() && ages[3] < Some(5),
        "{ages:?}"
    );
    let expected = [
        status("gone.job", false, 1, 0, 0),
        status("shop.beat", true, 0, 0, 0),
        status("shop.make", true, 0, 0, 4),
        status("shop.quick", true, 1, 1, 0),
    ];
    assert_eq!(all, expected);

    database.remove_job(&TEST, ids[0]).await.unwrap();
    let missing = Err(CommandError::NotFound("given-up job"));
    assert_eq!(database.remove_job(&TEST, ids[0]).await, missing);
    // Only a job that was given up can be removed or run again.
    assert_eq!(database.remove_job(&TEST, taken[0].id).await, missing);
    assert_eq!(database.retry_job(&TEST, taken[0].id).await, missing);
    database.retry_job(&TEST, ids[1]).await.unwrap();
    let row = row(&db, ids[1]).await;
    assert_eq!((&*row.state, row.attempts), ("waiting", 0));
    assert_eq!(database.retry_jobs(&TEST, "shop.quick").await, Ok(0));
    assert_eq!(database.retry_jobs(&TEST, "shop.make").await, Ok(2));
    let changes = "SELECT count(*) FROM kernel.change
        WHERE kind = 'kernel.job' AND action IN ('retried', 'removed')";
    assert_eq!(project.number(changes).await, 4);
}

#[sqlx::test]
async fn another_worker_finishes_the_job_of_a_crashed_one(db: PgPool) {
    let project = project(&db).await;
    let ids = [project.quick("a", 0).await, project.quick("b", 0).await];
    let short = Duration::from_secs(2);
    let kinds = [("shop.quick", 5)];
    // It takes them, and is never heard of again.
    let taken = project.database.take_jobs(&kinds, short).await.unwrap();
    assert_eq!(taken.len(), 2);
    assert!(
        project
            .database
            .take_jobs(&kinds, short)
            .await
            .unwrap()
            .is_empty()
    );
    // This one crashed in its last attempt.
    let last = "UPDATE kernel.job SET attempts = 10 WHERE id = $1";
    sqlx::query(last).bind(ids[1]).execute(&db).await.unwrap();

    let _worker = Running::start(project.worker());
    sleep(Duration::from_secs(1)).await;
    assert_eq!(project.number(RESULTS).await, 0, "too early");
    let waited = project.wait_for(RESULTS, 1).await;
    assert!(waited < Duration::from_secs(3), "{waited:?}");
    assert_eq!(project.results().await, ["a"]);
    project
        .wait_for(
            "SELECT count(*) FROM kernel.job WHERE state = 'given_up'",
            1,
        )
        .await;
    let jobs = project.database.given_up_jobs(1).await.unwrap();
    let reason = "internal error: the program ended during the last attempt";
    assert_eq!((jobs[0].id, &*jobs[0].reason), (ids[1], reason));
}

/// A frozen worker goes on when another one has its job.
#[sqlx::test]
async fn only_the_worker_that_has_a_job_can_end_it(db: PgPool) {
    let project = project(&db).await;
    let database = &project.database;
    let id = project.quick("a", 0).await;
    let kinds = [("shop.quick", 1)];
    let kind = project.registry.jobs()[1];
    let old = database.take_jobs(&kinds, Duration::ZERO).await.unwrap();
    let new = database.take_jobs(&kinds, KEEP).await.unwrap();
    assert_eq!((old[0].id, old[0].attempts), (id, 1));
    assert_eq!((new[0].id, new[0].attempts), (id, 2));
    let save = |name: &str| Save {
        job: id,
        name: name.to_owned(),
    };
    let work = old[0].work(&kind, database, None);
    let error = work.finish_with(&save("old")).await.unwrap_err();
    assert_eq!(
        error,
        CommandError::Conflict("another worker has this job now")
    );
    assert!(!work.is_finished());
    let error = CommandError::internal("x");
    assert_eq!(database.renew_job(id, 1, KEEP).await, Ok(false));
    assert_eq!(database.end_job(id, 1).await, Ok(false));
    assert_eq!(database.give_back_job(id, 1).await, Ok(false));
    assert_eq!(
        database.fail_job(id, 1, &error, Failure::GiveUp).await,
        Ok(false)
    );
    assert_eq!(project.number(RUNNING).await, 1);
    let work = new[0].work(&kind, database, None);
    work.finish_with(&save("new")).await.unwrap();
    assert!(work.is_finished());
    assert_eq!(project.results().await, ["new"]);
    // And only once.
    work.finish_with(&save("again")).await.unwrap_err();
    assert_eq!(project.results().await, ["new"]);
}

#[sqlx::test]
async fn a_long_job_is_kept(db: PgPool) {
    let project = project(&db).await;
    let short = Duration::from_millis(1500);
    let workers: Vec<_> = (0..3)
        .map(|_| Running::start(project.worker().keep_jobs_for(short)))
        .collect();
    project.quick("a", 5000).await;
    project.wait_for(RESULTS, 1).await;
    assert_eq!(project.number(ATTEMPTS).await, 1);
    assert_eq!(project.number(JOBS).await, 0);
    drop(workers);
}

/// Another worker has the job. This one notices it when it renews the job, and not only at the end of
/// its time.
#[sqlx::test]
async fn a_worker_stops_a_job_that_it_has_lost(db: PgPool) {
    let project = project(&db).await;
    let keep = Duration::from_secs(15);
    let worker = Running::start(project.worker().keep_jobs_for(keep));
    // More than the places of this kind.
    project.add((0..5).map(|_| Beat).collect()).await;
    let places = "SELECT count(DISTINCT job) FROM shop.attempt";
    project.wait_for(places, 4).await;
    project
        .sql(
            "UPDATE kernel.job SET attempts = 7, next_at = now() + interval '1 hour'
             WHERE state = 'running'",
        )
        .await;
    // The next one gets a place, and the others are silent.
    // It renews after 5 seconds, and its time would end after 10 or more.
    let waited = project.wait_for(places, 5).await;
    assert!(waited < Duration::from_secs(9), "{waited:?}");
    sleep(Duration::from_millis(1500)).await;
    let old = "SELECT count(*) FROM shop.attempt a JOIN kernel.job j ON j.id = a.job
        WHERE j.attempts = 7 AND a.began > clock_timestamp() - interval '1 second'";
    assert_eq!(project.number(old).await, 0);
    assert_eq!(project.number(RUNNING).await, 5);
    // The last one is given back.
    worker.stop().await;
    assert_eq!(project.number(RUNNING).await, 4);
}

/// All connections of the worker end, again and again.
#[sqlx::test]
async fn lost_connections_do_no_harm(db: PgPool) {
    let project = project(&db).await;
    let _worker = Running::start(project.worker().keep_jobs_for(Duration::from_secs(3)));
    let job = |n: usize| Quick {
        name: format!("{n:03}"),
        wait_ms: 50,
    };
    project.add((0..200).map(job).collect()).await;
    for _ in 0..25 {
        sleep(Duration::from_millis(100)).await;
        project
            .sql(
                "SELECT pg_terminate_backend(pid) FROM pg_stat_activity
                 WHERE application_name = 'worker' AND datname = current_database()",
            )
            .await;
    }
    // Some failed, and would wait for 10 seconds or more.
    for _ in 0..100 {
        project
            .sql("UPDATE kernel.job SET next_at = now() WHERE state = 'waiting'")
            .await;
        if project.number(JOBS).await == 0 {
            break;
        }
        sleep(Duration::from_millis(200)).await;
    }
    let expected: Vec<_> = (0..200).map(|n| format!("{n:03}")).collect();
    assert_eq!(project.results().await, expected);
}

#[sqlx::test]
async fn a_slow_kind_does_not_hold_up_others(db: PgPool) {
    let project = project(&db).await;
    let slow = |n: usize| Make {
        name: n.to_string(),
        how: How::Forever,
    };
    project.add((0..50).map(slow).collect()).await;
    let _worker = Running::start(project.worker());
    project.wait_for(ATTEMPTS, 2).await;
    for n in 0..20 {
        project.quick(&n.to_string(), 0).await;
        let waited = project.wait_for(RESULTS, n + 1).await;
        assert!(waited < Duration::from_secs(2), "{waited:?}");
        // Never more than the 2 places.
        assert!(project.number(RUNNING).await <= 3);
    }
}

#[sqlx::test]
async fn a_stopped_worker_gives_jobs_back(db: PgPool) {
    let project = project(&db).await;
    let worker = Running::start(project.worker());
    project.quick("short", 2000).await;
    let long = project.quick("long", 60_000).await;
    project.wait_for(ATTEMPTS, 2).await;
    let stop = tokio::spawn(worker.stop());
    sleep(Duration::from_millis(500)).await;
    let new = project.quick("new", 0).await;
    let took = stop.await.unwrap();
    assert!(
        took > Duration::from_secs(4) && took < Duration::from_secs(7),
        "{took:?}"
    );
    assert_eq!(project.results().await, ["short"]);
    for id in [long, new] {
        let row = row(&db, id).await;
        assert_eq!((&*row.state, row.attempts), ("waiting", 0));
        assert!(row.pause <= 0.0);
    }
    // Without jobs, it stops at once.
    let worker = Running::start(project.worker());
    project.sql("DELETE FROM kernel.job").await;
    sleep(Duration::from_millis(300)).await;
    let took = worker.stop().await;
    assert!(took < Duration::from_secs(6), "{took:?}");
}
