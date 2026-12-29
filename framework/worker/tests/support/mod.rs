//! A sample module with jobs that end in every way, and with a follower.

#![allow(dead_code, reason = "not every test file needs everything")]

#[path = "../../../kernel/tests/support/notes.rs"]
mod notes;

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, Follow, Follower};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Temporary, Tx};
use ecomminux_kernel::job::{Job, JobKind, Work};
use ecomminux_kernel::{Migrator, Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use notes::Notes;
use serde::{Deserialize, Serialize};
use sqlx::migrate::{Migration, MigrationType};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, SqlSafeStr};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep};

pub(crate) const TEST: Caller = Caller::system("test");

pub(crate) struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<Make>(),
            JobKind::of::<Quick>(),
            JobKind::of::<Beat>(),
        ]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![Follower::of::<Names>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        // Nothing stops a job from saving the same result twice.
        let sql = "CREATE TABLE attempt (job bigint, began timestamptz DEFAULT clock_timestamp());
            CREATE TABLE result (job bigint, name text);
            CREATE TABLE item (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text);
            CREATE TABLE copy (id bigint PRIMARY KEY, name text);
            CREATE TABLE update_count (ids bigint);
            CREATE TABLE broken (how text);";
        let sql = AssertSqlSafe(sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) enum How {
    /// Saves the result together with the end of the job.
    Finish,
    /// Saves the result, and then ends.
    End,
    /// The first two attempts fail.
    FailTwice,
    Outside,
    Invalid,
    NotFound,
    Internal,
    Panic,
    Forever,
}

/// Has 2 places, 3 attempts and 3 seconds.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Make {
    pub(crate) name: String,
    pub(crate) how: How,
}

impl Job for Make {
    const NAME: &'static str = "shop.make";
    const LIMIT: Duration = Duration::from_secs(3);
    const ATTEMPTS: u32 = 3;
    const AT_ONCE: u32 = 2;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let job = work.id();
        let database = work.database();
        let attempts = database.execute(&work.caller(), &Begin { job }).await?;
        let save = Save {
            job,
            name: self.name.clone(),
        };
        match self.how {
            How::End => return database.execute(&work.caller(), &save).await,
            How::Finish => {}
            How::FailTwice if attempts > 2 => {}
            How::FailTwice | How::Outside => {
                return Err(CommandError::Temporary(Temporary::Outside));
            }
            How::Invalid => {
                let mut problems = Problems::default();
                problems.check(false, "name", "wrong", &format!("{} is wrong", self.name));
                return problems.into_result();
            }
            How::NotFound => return Err(CommandError::NotFound("photo")),
            How::Internal => return Err(CommandError::internal("a mistake")),
            How::Panic => panic!("on purpose"),
            How::Forever => sleep(Duration::from_secs(1000)).await,
        }
        work.finish_with(&save).await
    }
}

/// Has the usual limits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Quick {
    pub(crate) name: String,
    pub(crate) wait_ms: u64,
}

impl Job for Quick {
    const NAME: &'static str = "shop.quick";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let job = work.id();
        let begin = Begin { job };
        work.database().execute(&work.caller(), &begin).await?;
        sleep(Duration::from_millis(self.wait_ms)).await;
        let name = self.name.clone();
        work.finish_with(&Save { job, name }).await
    }
}

/// Shows that it still runs, 10 times a second for an hour.
#[derive(Serialize, Deserialize)]
pub(crate) struct Beat;

impl Job for Beat {
    const NAME: &'static str = "shop.beat";
    const LIMIT: Duration = Duration::from_secs(3600);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        loop {
            let begin = Begin { job: work.id() };
            work.database().execute(&work.caller(), &begin).await?;
            sleep(Duration::from_millis(100)).await;
        }
    }
}

/// No module lists it.
#[derive(Serialize, Deserialize)]
pub(crate) struct Forgotten;

impl Job for Forgotten {
    const NAME: &'static str = "shop.forgotten";
    async fn run(&self, _: &Work) -> Result<(), CommandError> {
        Ok(())
    }
}

/// Returns the number of attempts.
struct Begin {
    job: i64,
}

impl Command for Begin {
    const NAME: &'static str = "shop.begin";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        sqlx::query("INSERT INTO shop.attempt (job) VALUES ($1)")
            .bind(self.job)
            .execute(tx.db())
            .await?;
        let sql = "SELECT count(*) FROM shop.attempt WHERE job = $1";
        let count = sqlx::query_scalar(sql).bind(self.job).fetch_one(tx.db());
        Ok(count.await?)
    }
}

pub(crate) struct Save {
    pub(crate) job: i64,
    pub(crate) name: String,
}

impl Command for Save {
    const NAME: &'static str = "shop.save";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("INSERT INTO shop.result VALUES ($1, $2)")
            .bind(self.job)
            .bind(&self.name)
            .execute(tx.db())
            .await?;
        tx.record("shop.result", self.job, "saved");
        Ok(())
    }
}

/// Leaves jobs behind, and then fails if it must.
pub(crate) struct Add<J> {
    pub(crate) jobs: Vec<J>,
    pub(crate) fail: bool,
}

impl<J: Job> Command for Add<J> {
    const NAME: &'static str = "shop.add";
    const ACCESS: Access = Access::Public;
    type Output = Vec<i64>;
    async fn run(&self, tx: &mut Tx) -> Result<Vec<i64>, CommandError> {
        tx.nothing_to_record();
        let mut ids = Vec::new();
        for job in &self.jobs {
            ids.push(tx.add_job(job).await?);
        }
        if self.fail {
            return Err(CommandError::Conflict("on purpose"));
        }
        Ok(ids)
    }
}

/// Adds a job that begins after this time.
pub(crate) struct AddLater(pub(crate) Duration);

impl Command for AddLater {
    const NAME: &'static str = "shop.add_later";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        let name = "later".to_owned();
        tx.add_job_after(&Quick { name, wait_ms: 0 }, self.0).await
    }
}

/// Keeps `shop.copy` equal to `shop.item`, in lower case.
struct Names;

impl Follow for Names {
    const NAME: &'static str = "shop.names";
    const KINDS: &'static [&'static str] = &["shop.item"];
    type Update = UpdateNames;

    fn update(changes: &[Change]) -> UpdateNames {
        let ids = changes.iter().map(|change| change.record_id).collect();
        UpdateNames { ids }
    }

    async fn build(database: &Database) -> Result<(), CommandError> {
        let sql = "SELECT id FROM shop.item UNION SELECT id FROM shop.copy";
        let ids = sqlx::query_scalar(sql).fetch_all(database.read()).await?;
        database.execute(&TEST, &UpdateNames { ids }).await
    }
}

struct UpdateNames {
    ids: Vec<i64>,
}

impl Command for UpdateNames {
    const NAME: &'static str = "shop.update_names";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let sql = "SELECT how FROM shop.broken";
        let broken: Option<String> = sqlx::query_scalar(sql).fetch_optional(tx.db()).await?;
        match broken.as_deref() {
            Some("panic") => panic!("on purpose"),
            Some(_) => return Err(CommandError::internal("broken")),
            None => {}
        }
        for sql in [
            "DELETE FROM shop.copy WHERE id = ANY ($1)",
            "INSERT INTO shop.copy SELECT id, lower(name) FROM shop.item WHERE id = ANY ($1)",
            "INSERT INTO shop.update_count VALUES (cardinality($1))",
        ] {
            sqlx::query(sql).bind(&self.ids).execute(tx.db()).await?;
        }
        Ok(())
    }
}

/// Adds, renames or removes an item.
pub(crate) enum ChangeItem {
    Add(&'static str),
    Rename(i64, &'static str),
    Remove(i64),
}

impl Command for ChangeItem {
    const NAME: &'static str = "shop.change";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let query = match self {
            Self::Add(name) => {
                sqlx::query_scalar("INSERT INTO shop.item (name) VALUES ($1) RETURNING id")
                    .bind(name)
            }
            Self::Rename(id, name) => {
                sqlx::query_scalar("UPDATE shop.item SET name = $1 WHERE id = $2 RETURNING id")
                    .bind(name)
                    .bind(id)
            }
            Self::Remove(id) => {
                sqlx::query_scalar("DELETE FROM shop.item WHERE id = $1 RETURNING id").bind(id)
            }
        };
        let id = query.fetch_one(tx.db()).await?;
        tx.record("shop.item", id, "changed");
        Ok(id)
    }
}

pub(crate) struct Project {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) registry: Registry,
    pub(crate) notes: Notes,
}

pub(crate) async fn project(db: &PgPool) -> Project {
    let notes = Notes::default();
    let registry = Registry::new(vec![Box::new(Shop), Box::new(notes.clone())]).unwrap();
    let options = (*db.connect_options()).clone();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new(options, &registry);
    Project {
        db: db.clone(),
        database,
        registry,
        notes,
    }
}

impl Project {
    /// With connections of its own, as in the real program.
    pub(crate) fn worker(&self) -> Worker {
        let options = (*self.db.connect_options()).clone();
        let options = options.application_name("worker");
        Worker::new(Database::new(options, &self.registry), &self.registry)
    }

    pub(crate) async fn add<J: Job>(&self, jobs: Vec<J>) -> Vec<i64> {
        let add = Add { jobs, fail: false };
        self.database.execute(&TEST, &add).await.unwrap()
    }

    pub(crate) async fn make(&self, name: &str, how: How) -> i64 {
        let name = name.to_owned();
        self.add(vec![Make { name, how }]).await[0]
    }

    pub(crate) async fn quick(&self, name: &str, wait_ms: u64) -> i64 {
        let name = name.to_owned();
        self.add(vec![Quick { name, wait_ms }]).await[0]
    }

    pub(crate) async fn number(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn results(&self) -> Vec<String> {
        let sql = "SELECT name FROM shop.result ORDER BY name";
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    pub(crate) async fn sql(&self, sql: &'static str) {
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    /// Asks the database until the answer is `expected`, and says how long it took.
    pub(crate) async fn wait_for(&self, sql: &'static str, expected: i64) -> Duration {
        let start = Instant::now();
        loop {
            let number = self.number(sql).await;
            if number == expected {
                return start.elapsed();
            }
            let waited = start.elapsed();
            assert!(waited < Duration::from_secs(20), "{sql}: {number}");
            sleep(Duration::from_millis(20)).await;
        }
    }
}

/// A worker that runs until it is stopped, or until it is dropped, which is like a crash.
pub(crate) struct Running {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Running {
    pub(crate) fn start(worker: Worker) -> Self {
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(async move { worker.run(stopped).await });
        Self { stop, task }
    }

    pub(crate) async fn stop(mut self) -> Duration {
        let start = Instant::now();
        self.stop.send_replace(true);
        (&mut self.task).await.unwrap();
        start.elapsed()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}
