//! Jobs that a module follows, and rounds. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use ecomminux_kernel::job::{
    AnyJob, Failure, Following, Job, JobEvent, JobFollower, JobKind, StartNow, Work,
};
use ecomminux_kernel::{Migrator, Module, Registry, Round, Status, set_up};
use ecomminux_worker::Worker;
use serde::{Deserialize, Serialize};
use sqlx::migrate::{Migration, MigrationType};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, PgConnection, SqlSafeStr};
use tokio::sync::watch;
use tokio::time::sleep;

const TEST: Caller = Caller::system("test");
const KEEP: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum How {
    End,
    Finish,
    Fail,
    Large,
}

#[derive(Serialize, Deserialize)]
struct Report {
    how: How,
    text: String,
}

fn report(how: How) -> AnyJob {
    let size = if matches!(how, How::Large) { 70_000 } else { 1 };
    let text = "x".repeat(size);
    AnyJob::of(&Report { how, text })
}

impl Job for Report {
    const NAME: &'static str = "office.report";
    const ATTEMPTS: u32 = 2;
    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        match self.how {
            How::Finish => work.finish_with(&Nothing).await,
            How::Fail => Err(CommandError::Temporary(Temporary::Outside)),
            How::End | How::Large => Ok(()),
        }
    }
}

struct Nothing;

impl Command for Nothing {
    const NAME: &'static str = "office.nothing";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

enum Do {
    Add(AnyJob, bool),
    Start(i64),
}

impl Command for Do {
    const NAME: &'static str = "office.do";
    const ACCESS: Access = Access::Public;
    type Output = (i64, Option<StartNow>);
    async fn run(&self, tx: &mut Tx) -> Result<Self::Output, CommandError> {
        tx.nothing_to_record();
        match self {
            Self::Add(job, true) => Ok((tx.add_followed_job(job).await?, None)),
            Self::Add(_, false) => {
                let (how, text) = (How::Fail, String::new());
                Ok((tx.add_job(&Report { how, text }).await?, None))
            }
            Self::Start(id) => Ok((*id, Some(tx.start_job_now(*id).await?))),
        }
    }
}

/// Writes down everything, and fails if the table `office.broken` has a row.
struct Diary;

impl JobFollower for Diary {
    fn happened<'a>(
        &'a self,
        db: &'a mut PgConnection,
        job: i64,
        event: JobEvent<'a>,
    ) -> Following<'a> {
        Box::pin(async move {
            let sql = "INSERT INTO office.diary (job, event) VALUES ($1, $2)";
            let write = sqlx::query(sql).bind(job).bind(format!("{event:?}"));
            write.execute(&mut *db).await?;
            let sql = "SELECT EXISTS (SELECT FROM office.broken)";
            if sqlx::query_scalar(sql).fetch_one(db).await? {
                return Err(CommandError::internal("the diary is broken"));
            }
            Ok(())
        })
    }
}

/// How often the rounds were done.
static ROUNDS: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

struct Office {
    follows: bool,
}

impl Module for Office {
    fn name(&self) -> &'static str {
        "office"
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<Report>()]
    }
    fn follower_of_jobs(&self) -> Option<Arc<dyn JobFollower>> {
        self.follows
            .then(|| Arc::new(Diary) as Arc<dyn JobFollower>)
    }
    fn rounds(&self) -> Vec<Round> {
        let second = Duration::from_secs(1);
        vec![
            Round::new("office.good", second, |_| async {
                ROUNDS[0].fetch_add(1, Ordering::Relaxed);
                Ok(())
            }),
            Round::new("office.fails", second, |_| async {
                ROUNDS[1].fetch_add(1, Ordering::Relaxed);
                Err(CommandError::Temporary(Temporary::Outside))
            }),
            Round::new("office.panics", second, |_| async {
                ROUNDS[2].fetch_add(1, Ordering::Relaxed);
                panic!("on purpose")
            }),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        let sql =
            "CREATE TABLE diary (id bigint GENERATED ALWAYS AS IDENTITY, job bigint, event text);
            CREATE TABLE broken (how text);";
        let sql = AssertSqlSafe(sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

struct Project {
    db: PgPool,
    registry: Registry,
    database: Database,
}

async fn project(db: &PgPool, follows: bool) -> Project {
    let registry = Registry::new(vec![Box::new(Office { follows })]).unwrap();
    let options = (*db.connect_options()).clone();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new(options, &registry);
    let db = db.clone();
    Project {
        db,
        registry,
        database,
    }
}

impl Project {
    async fn add(&self, how: How) -> i64 {
        let job = Do::Add(report(how), true);
        self.database.execute(&TEST, &job).await.unwrap().0
    }

    async fn start(&self, id: i64) -> StartNow {
        let start = Do::Start(id);
        let (_, answer) = self.database.execute(&TEST, &start).await.unwrap();
        answer.unwrap()
    }

    async fn run(&self) -> usize {
        let worker = Worker::new(self.database.clone(), &self.registry);
        worker.run_waiting_jobs().await
    }

    async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    /// Everything that the follower heard of this job.
    async fn diary(&self, job: i64) -> Vec<String> {
        let sql = "SELECT event FROM office.diary WHERE job = $1 ORDER BY id";
        let rows = sqlx::query_scalar(sql).bind(job).fetch_all(&self.db);
        rows.await.unwrap()
    }

    async fn states(&self) -> Vec<String> {
        let sql = "SELECT state FROM kernel.job ORDER BY id";
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }
}

#[sqlx::test]
async fn the_follower_hears_how_each_job_goes(db: PgPool) {
    let project = project(&db, true).await;
    for how in [How::End, How::Finish] {
        let id = project.add(how).await;
        assert_eq!(project.run().await, 1);
        let expected = ["Began { attempt: 1 }", "Done"];
        assert_eq!(project.diary(id).await, expected, "{how:?}");
    }
    let id = project.add(How::Fail).await;
    assert_eq!(project.run().await, 1);
    assert_eq!(project.states().await, ["waiting"]);
    // It has a pause, which ends now.
    assert_eq!(project.run().await, 0);
    assert_eq!(project.start(id).await, StartNow::Soon);
    assert_eq!(project.run().await, 1);
    let diary = project.diary(id).await;
    assert_eq!(diary.len(), 4, "{diary:?}");
    assert!(diary[1].starts_with("Failed { reason: "), "{diary:?}");
    assert_eq!(diary[2], "Began { attempt: 2 }");
    assert!(diary[3].starts_with("GivenUp { reason: "), "{diary:?}");
    // The follower has the reason, so nothing stays.
    assert_eq!(project.states().await, [""; 0]);

    // A usual job is kept, and the follower does not hear of it.
    let usual = Do::Add(report(How::Fail), false);
    let (id, _) = project.database.execute(&TEST, &usual).await.unwrap();
    project.run().await;
    project.start(id).await;
    project.run().await;
    assert_eq!(project.states().await, ["given_up"]);
    assert_eq!(project.diary(id).await, [""; 0]);
}

#[sqlx::test]
async fn a_worker_that_stops_or_has_lost_the_job(db: PgPool) {
    let project = project(&db, true).await;
    let id = project.add(How::End).await;
    let database = &project.database;
    let kinds = [("office.report", 1)];
    database.take_jobs(&kinds, KEEP).await.unwrap();
    assert_eq!(database.give_back_job(id, 1).await, Ok(true));
    database.take_jobs(&kinds, Duration::ZERO).await.unwrap();
    // The worker crashed, so another one takes it.
    database.take_jobs(&kinds, KEEP).await.unwrap();
    let error = CommandError::Temporary(Temporary::Outside);
    assert_eq!(database.end_job(id, 1).await, Ok(false));
    assert_eq!(database.give_back_job(id, 1).await, Ok(false));
    let fail = database.fail_job(id, 1, &error, Failure::GiveUp).await;
    assert_eq!(fail, Ok(false));
    assert_eq!(database.end_job(id, 2).await, Ok(true));
    let expected = [
        "Began { attempt: 1 }",
        "GivenBack",
        "Began { attempt: 1 }",
        "Began { attempt: 2 }",
        "Done",
    ];
    assert_eq!(project.diary(id).await, expected);
}

/// Both are saved, or none.
#[sqlx::test]
async fn an_error_of_the_follower_changes_nothing(db: PgPool) {
    let project = project(&db, true).await;
    let id = project.add(How::Finish).await;
    let database = &project.database;
    let kinds = [("office.report", 1)];
    let broken = "INSERT INTO office.broken VALUES ('yes')";
    project.sql(broken).await;
    assert!(database.take_jobs(&kinds, KEEP).await.is_err());
    assert_eq!(project.states().await, ["waiting"]);
    project.sql("DELETE FROM office.broken").await;
    let taken = database.take_jobs(&kinds, KEEP).await.unwrap().remove(0);
    project.sql(broken).await;
    let error = CommandError::Temporary(Temporary::Outside);
    assert!(database.end_job(id, 1).await.is_err());
    assert!(database.give_back_job(id, 1).await.is_err());
    for failure in [Failure::TryAgain, Failure::GiveUp] {
        assert!(database.fail_job(id, 1, &error, failure).await.is_err());
    }
    let kind = project.registry.jobs()[0];
    let work = taken.work(&kind, database, None);
    assert!(kind.run(work, taken.input).await.is_err());
    assert_eq!(project.states().await, ["running"]);
    assert_eq!(project.diary(id).await, ["Began { attempt: 1 }"]);
}

/// The module that followed it is not in the project any more, so nobody else has the reason.
#[sqlx::test]
async fn without_a_follower_a_job_is_kept(db: PgPool) {
    let project = project(&db, false).await;
    let id = project.add(How::Fail).await;
    project.run().await;
    project.start(id).await;
    project.run().await;
    assert_eq!(project.states().await, ["given_up"]);
    assert_eq!(project.start(id).await, StartNow::Ended);
}

#[sqlx::test]
async fn a_job_can_start_now(db: PgPool) {
    let project = project(&db, true).await;
    let id = project.add(How::End).await;
    // One that is already due stays at its place in the line.
    project
        .sql("UPDATE kernel.job SET next_at = '2020-01-01Z'")
        .await;
    assert_eq!(project.start(id).await, StartNow::Soon);
    let sql = "SELECT next_at = '2020-01-01Z' FROM kernel.job";
    let kept: bool = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
    assert!(kept);
    let kinds = [("office.report", 1)];
    project.database.take_jobs(&kinds, KEEP).await.unwrap();
    assert_eq!(project.start(id).await, StartNow::Running);
    assert_eq!(project.database.end_job(id, 1).await, Ok(true));
    assert_eq!(project.start(id).await, StartNow::Ended);
    let large = Do::Add(report(How::Large), true);
    assert!(project.database.execute(&TEST, &large).await.is_err());
}

/// One that fails or panics is repeated, and does not stop the others.
#[sqlx::test]
async fn rounds_go_on(db: PgPool) {
    let project = project(&db, true).await;
    let (stop, stopped) = watch::channel(false);
    let worker = Worker::new(project.database.clone(), &project.registry);
    let task = tokio::spawn(async move { worker.run(stopped).await });
    let done = || ROUNDS.iter().map(|round| round.load(Ordering::Relaxed));
    for _ in 0..100 {
        if done().all(|times| times >= 2) {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    assert!(done().all(|times| times >= 2), "{ROUNDS:?}");
    stop.send_replace(true);
    task.await.unwrap();
    let before: Vec<_> = done().collect();
    sleep(Duration::from_millis(1500)).await;
    assert_eq!(done().collect::<Vec<_>>(), before);
}
