//! Indexes on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, ReaderError};
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use ecomminux_kernel::index::{Index, IndexKind, Indexer, Slot, Taken};
use ecomminux_kernel::{Migrator, Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use sqlx::migrate::{Migration, MigrationType};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, SqlSafeStr};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep};

const TEST: Caller = Caller::system("test");

/// People with the names of their streets. `V` is the version, and `KEEP` how many milliseconds the old
/// place stays.
struct Search<const V: i32, const KEEP: u64>;

impl<const V: i32, const KEEP: u64> Index for Search<V, KEEP> {
    const NAME: &'static str = "town.search";
    const VERSION: i32 = V;
    const KINDS: &'static [&'static str] = &["town.person", "town.street"];
    const KEEP_OLD: Duration = Duration::from_millis(KEEP);
    type Write = WriteEntries;
    type Empty = EmptyEntries;

    async fn affected(database: &Database, changes: &[Change]) -> Result<Vec<i64>, CommandError> {
        // A test can hold this lock.
        sqlx::query("SELECT pg_advisory_xact_lock_shared(1)")
            .execute(database.read())
            .await?;
        let of = |kind| {
            let changes = changes.iter().filter(move |change| change.kind == kind);
            changes.map(|change| change.record_id).collect::<Vec<_>>()
        };
        let mut people = of("town.person");
        let sql = "SELECT id FROM town.person WHERE street_id = ANY ($1)";
        let there = sqlx::query_scalar(sql).bind(of("town.street"));
        let there: Vec<i64> = there.fetch_all(database.read()).await?;
        people.extend(there);
        Ok(people)
    }

    async fn records(
        database: &Database,
        after: i64,
        limit: i64,
    ) -> Result<Vec<i64>, CommandError> {
        let sql = "SELECT id FROM town.person WHERE id > $1 ORDER BY id LIMIT $2";
        let ids = sqlx::query_scalar(sql).bind(after).bind(limit);
        let mut ids: Vec<i64> = ids.fetch_all(database.read()).await?;
        let sql = "SELECT EXISTS (SELECT FROM town.broken WHERE how = 'order')";
        if sqlx::query_scalar(sql).fetch_one(database.read()).await? {
            ids.reverse();
        }
        Ok(ids)
    }

    fn write(slot: Slot, records: &[i64]) -> WriteEntries {
        WriteEntries {
            slot,
            people: records.to_vec(),
            version: V,
        }
    }

    fn empty(slot: Slot) -> EmptyEntries {
        EmptyEntries { slot }
    }

    fn tables(slot: Slot) -> &'static [&'static str] {
        match slot.number() {
            0 => &["town.entry_0"],
            _ => &["town.entry_1"],
        }
    }
}

struct WriteEntries {
    slot: Slot,
    people: Vec<i64>,
    version: i32,
}

impl Command for WriteEntries {
    const NAME: &'static str = "town.write_entries";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let sql = "SELECT EXISTS (SELECT FROM town.broken WHERE how = 'write')";
        if sqlx::query_scalar(sql).fetch_one(tx.db()).await? {
            return Err(CommandError::internal("broken"));
        }
        for sql in [
            "DELETE FROM town.entry WHERE slot = $1 AND id = ANY ($2) AND $3::integer > 0",
            "INSERT INTO town.entry SELECT $1, p.id, p.name || ' ' || s.name, $3
             FROM town.person p JOIN town.street s ON s.id = p.street_id WHERE p.id = ANY ($2)",
            "INSERT INTO town.write SELECT $1, cardinality($2), $3",
        ] {
            sqlx::query(sql)
                .bind(self.slot.number())
                .bind(&self.people)
                .bind(self.version)
                .execute(tx.db())
                .await?;
        }
        Ok(())
    }
}

struct EmptyEntries {
    slot: Slot,
}

impl Command for EmptyEntries {
    const NAME: &'static str = "town.empty_entries";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let sql = match self.slot.number() {
            0 => "TRUNCATE town.entry_0",
            _ => "TRUNCATE town.entry_1",
        };
        sqlx::query(sql).execute(tx.db()).await?;
        Ok(())
    }
}

struct Town<const V: i32, const KEEP: u64>;

impl<const V: i32, const KEEP: u64> Module for Town<V, KEEP> {
    fn name(&self) -> &'static str {
        "town"
    }
    fn indexes(&self) -> Vec<IndexKind> {
        vec![IndexKind::of::<Search<V, KEEP>>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        let sql =
            "CREATE TABLE street (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text);
            CREATE TABLE person (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text,
                street_id bigint NOT NULL);
            CREATE TABLE entry (slot smallint, id bigint, name text, version integer,
                PRIMARY KEY (slot, id)) PARTITION BY LIST (slot);
            CREATE TABLE entry_0 PARTITION OF entry FOR VALUES IN (0);
            CREATE TABLE entry_1 PARTITION OF entry FOR VALUES IN (1);
            CREATE TABLE write (slot smallint, people integer, version integer);
            CREATE TABLE broken (how text);
            INSERT INTO street (name) VALUES ('Long Street'), ('Short Street');";
        let sql = AssertSqlSafe(sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

enum Edit {
    Add,
    Rename(i64),
    Remove(i64),
    RenameStreet(i64),
}

impl Command for Edit {
    const NAME: &'static str = "town.edit";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let (kind, sql, id) = match self {
            Self::Add => (
                "town.person",
                "INSERT INTO town.person (name, street_id) SELECT 'New', 1 + $1 RETURNING id",
                0,
            ),
            Self::Rename(id) => (
                "town.person",
                "UPDATE town.person SET name = name || '!' WHERE id = $1 RETURNING id",
                *id,
            ),
            Self::Remove(id) => (
                "town.person",
                "DELETE FROM town.person WHERE id = $1 RETURNING id",
                *id,
            ),
            Self::RenameStreet(id) => (
                "town.street",
                "UPDATE town.street SET name = name || '!' WHERE id = $1 RETURNING id",
                *id,
            ),
        };
        let id = sqlx::query_scalar(sql).bind(id).fetch_one(tx.db()).await?;
        tx.record(kind, id, "changed");
        Ok(id)
    }
}

/// How many people differ from the index, or are not in it, or are only there.
const DIFFERENT: &str = "SELECT count(*) FROM (
        SELECT p.id, p.name || ' ' || s.name AS name
        FROM town.person p JOIN town.street s ON s.id = p.street_id) p
    FULL JOIN (SELECT * FROM town.entry WHERE slot =
        (SELECT slot FROM kernel.index_state)) e USING (id)
    WHERE p.name IS DISTINCT FROM e.name";
const IS_READY: &str = "SELECT count(*) FROM kernel.index_state
    WHERE slot IS NOT NULL AND building IS NULL AND NOT wanted";
const VERSION: &str = "SELECT coalesce(max(version), 0)::bigint FROM kernel.index_state";

struct Project {
    db: PgPool,
    database: Database,
    registry: Registry,
}

/// A program with this version of the index, and this many people.
async fn project<const V: i32, const KEEP: u64>(db: &PgPool, people: i64) -> Project {
    let registry = Registry::new(vec![Box::new(Town::<V, KEEP>)]).unwrap();
    let options = (*db.connect_options()).clone();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    // Not in the change log.
    sqlx::query(
        "INSERT INTO town.person (name, street_id)
         SELECT 'Person ' || n, 1 + n % 2 FROM generate_series(1, $1) n",
    )
    .bind(people)
    .execute(db)
    .await
    .unwrap();
    Project {
        db: db.clone(),
        database: Database::new(options, &registry),
        registry,
    }
}

impl Project {
    fn start(&self) -> Running {
        let options = (*self.db.connect_options()).clone();
        let worker = Worker::new(Database::new(options, &self.registry), &self.registry);
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(async move { worker.run(stopped).await });
        Running { _stop: stop, task }
    }

    async fn edit(&self, edit: Edit) -> i64 {
        self.database.execute(&TEST, &edit).await.unwrap()
    }

    async fn rebuild(&self) {
        let name = "town.search";
        self.database.rebuild_index(&TEST, name).await.unwrap();
    }

    async fn sql(&self, sql: &'static str) {
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    async fn number(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    async fn wait_for(&self, sql: &'static str, expected: i64) -> Duration {
        let start = Instant::now();
        loop {
            let number = self.number(sql).await;
            let waited = start.elapsed();
            if number == expected {
                return waited;
            }
            assert!(waited < Duration::from_secs(20), "{sql}: {number}");
            sleep(Duration::from_millis(10)).await;
        }
    }

    /// Takes the index without a worker.
    async fn take(&self) -> Box<Indexer> {
        match self.registry.indexes()[0].take(&self.database).await {
            Ok(Taken::Yes(indexer)) => indexer,
            other => panic!("{other:?}"),
        }
    }

    /// Ends the connection of the worker that has the index, as a broken network would.
    async fn cut_off(&self) {
        self.sql(
            "SELECT pg_terminate_backend(pid) FROM pg_locks
             WHERE locktype = 'advisory' AND objsubid = 1 AND granted AND (classid, objid) <> (0, 1)
                 AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
        )
        .await;
        self.nobody_has_it().await;
    }

    async fn nobody_has_it(&self) {
        let locks = "SELECT count(*) FROM pg_locks
            WHERE locktype = 'advisory' AND granted AND (classid, objid) <> (0, 1)
                AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
        self.wait_for(locks, 0).await;
    }
}

/// A worker. Dropping it is like a crash.
struct Running {
    _stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Does everything that is to do now.
async fn work(indexer: &mut Indexer) {
    while indexer.step().await.unwrap() {}
}

#[sqlx::test]
async fn an_index_is_built_and_follows(db: PgPool) {
    let project = project::<1, 1000>(&db, 3000).await;
    let database = &project.database;
    let slot = database.index_slot::<Search<1, 1000>>().await;
    assert_eq!(slot, Err(CommandError::Temporary(Temporary::Unavailable)));
    assert_eq!(database.indexes().await.unwrap()[0].state, "waiting");

    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
    let status = database.indexes().await.unwrap().remove(0);
    assert_eq!(status.state, "ready");
    assert_eq!((status.version, status.written), (Some(1), None));
    assert!(database.index_slot::<Search<1, 1000>>().await.is_ok());

    let id = project.edit(Edit::Add).await;
    project.edit(Edit::Remove(5)).await;
    let waited = project.wait_for(DIFFERENT, 0).await;
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    project.edit(Edit::Rename(id)).await;
    // 1,500 people live there.
    project.edit(Edit::RenameStreet(1)).await;
    assert!(project.number(DIFFERENT).await > 1000);
    let waited = project.wait_for(DIFFERENT, 0).await;
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    let error = database.rebuild_index(&TEST, "town.other").await;
    assert_eq!(error, Err(CommandError::NotFound("index")));
}

#[sqlx::test]
async fn an_empty_index_is_ready(db: PgPool) {
    let project = project::<1, 1000>(&db, 0).await;
    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
}

/// When each person was added or removed.
type Known = Arc<Mutex<HashMap<i64, (Instant, Option<Instant>)>>>;

/// Much longer than usual, because everything can stand still for seconds on a busy computer.
const LATE: Duration = Duration::from_secs(10);

/// Reads the index again and again, and returns how often.
async fn read_all_the_time(
    database: Database,
    known: Known,
    stopped: watch::Receiver<bool>,
) -> u32 {
    let mut count = 0;
    while !*stopped.borrow() {
        let start = Instant::now();
        // On a busy computer, PostgreSQL needs seconds to open a connection. A client tries again too.
        let slot = match database.index_slot::<Search<1, 1000>>().await {
            Err(CommandError::Temporary(Temporary::Busy)) => continue,
            slot => slot.unwrap(),
        };
        let has_slot = Instant::now();
        // A slow reader, now and then.
        if count % 10 == 0 {
            sleep(Duration::from_millis(400)).await;
        }
        let sql = "SELECT id FROM town.entry WHERE slot = $1";
        let ids = sqlx::query_scalar(sql).bind(slot.number());
        let ids: Vec<i64> = match ids.fetch_all(database.read()).await {
            Err(sqlx::Error::PoolTimedOut) => continue,
            ids => ids.unwrap(),
        };
        let ids: std::collections::HashSet<_> = ids.into_iter().collect();
        // On a busy computer, a read can take longer than the old place stays. Nothing is promised then.
        let took = has_slot.elapsed();
        if took > Duration::from_millis(900) {
            continue;
        }
        for (id, (added, removed)) in known.lock().unwrap().iter() {
            let is_there = ids.contains(id);
            match removed {
                None => assert!(
                    is_there || *added + LATE > start,
                    "{id} is not there, {took:?}"
                ),
                Some(removed) => {
                    assert!(
                        !is_there || *removed + LATE > start,
                        "{id} is still there, {took:?}"
                    );
                }
            }
        }
        count += 1;
    }
    count
}

#[sqlx::test]
async fn readers_notice_no_rebuild(db: PgPool) {
    let project = project::<1, 1000>(&db, 5000).await;
    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
    let begin = Instant::now();
    let known: Known = Arc::default();
    for id in 1..=5000 {
        // The index has them already, so they may never be missing.
        known.lock().unwrap().insert(id, (begin - LATE, None));
    }
    let (stop, stopped) = watch::channel(false);
    let read = || {
        let database = project.database.clone();
        read_all_the_time(database, known.clone(), stopped.clone())
    };
    let readers: Vec<_> = (0..4).map(|_| tokio::spawn(read())).collect();
    let switched = "SELECT count(*) FROM kernel.change WHERE kind = 'kernel.index'";
    for round in 2..=6 {
        project.rebuild().await;
        let mut step = 0;
        while project.number(switched).await < round {
            let id = project.edit(Edit::Add).await;
            known.lock().unwrap().insert(id, (Instant::now(), None));
            let removed = round * 700 + step;
            step += 1;
            project.edit(Edit::Remove(removed)).await;
            let now = Some(Instant::now());
            known.lock().unwrap().get_mut(&removed).unwrap().1 = now;
            assert!(step < 700 && begin.elapsed() < Duration::from_secs(60));
            sleep(Duration::from_millis(5)).await;
        }
    }
    stop.send_replace(true);
    let mut count = 0;
    for reader in readers {
        count += reader.await.unwrap();
    }
    assert!(count > 200, "{count} reads");
    project.wait_for(DIFFERENT, 0).await;
}

#[sqlx::test]
async fn a_new_version_builds_and_an_old_one_does_not(db: PgPool) {
    let old = project::<1, 200>(&db, 1000).await;
    let old_worker = old.start();
    old.wait_for(IS_READY, 1).await;
    let new = project::<2, 200>(&db, 0).await;
    let new_worker = new.start();
    sleep(Duration::from_millis(500)).await;
    assert_eq!(old.number(VERSION).await, 1);
    // What only the new version has cannot be read yet.
    let database = &new.database;
    assert!(database.index_slot::<Search<2, 200>>().await.is_ok());
    let since = database.index_slot_since::<Search<2, 200>>(2).await;
    let again = CommandError::Temporary(Temporary::Unavailable);
    assert_eq!(since.unwrap_err(), again);
    drop(old_worker);
    old.wait_for(VERSION, 2).await;
    assert!(database.index_slot_since::<Search<2, 200>>(2).await.is_ok());
    let entries = "SELECT count(*) FROM town.entry WHERE version = 2
        AND slot = (SELECT slot FROM kernel.index_state)";
    assert_eq!(old.number(entries).await, 1000);

    // Back to the old program.
    drop(new_worker);
    old.nobody_has_it().await;
    let old_worker = old.start();
    old.edit(Edit::Add).await;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(old.number(VERSION).await, 2);
    assert_eq!(old.number(DIFFERENT).await, 1);
    // It asks every 5 seconds.
    old.rebuild().await;
    old.wait_for(VERSION, 1).await;
    old.wait_for(DIFFERENT, 0).await;
    drop(old_worker);
}

/// An unfinished rebuild of a newer or an older version.
#[sqlx::test]
async fn an_unfinished_rebuild_belongs_to_its_version(db: PgPool) {
    let old = project::<1, 0>(&db, 1000).await;
    let new = project::<2, 0>(&db, 0).await;
    work(&mut *old.take().await).await;
    old.nobody_has_it().await;
    let mut indexer = new.take().await;
    indexer.step().await.unwrap();
    indexer.step().await.unwrap();
    drop(indexer);
    old.nobody_has_it().await;
    let taken = old.registry.indexes()[0].take(&old.database).await;
    assert!(matches!(taken, Ok(Taken::Newer)), "{taken:?}");
    // An operator wants the old one, and it crashes. It may go on.
    old.rebuild().await;
    let mut indexer = old.take().await;
    indexer.step().await.unwrap();
    // It has not continued the other one.
    let written = "SELECT written FROM kernel.index_state";
    assert_eq!(old.number(written).await, 0);
    drop(indexer);
    old.nobody_has_it().await;
    work(&mut *old.take().await).await;
    let states = "SELECT count(*) FROM kernel.index_state WHERE building IS NULL AND version = 1";
    assert_eq!(old.number(states).await, 1);
    // Nothing of the other version is in it.
    let others = "SELECT count(*) FROM town.entry WHERE version <> 1
        AND slot = (SELECT slot FROM kernel.index_state)";
    assert_eq!(old.number(others).await, 0);
    assert_eq!(old.number(DIFFERENT).await, 0);

    // The same with a complete index of the new version.
    old.nobody_has_it().await;
    work(&mut *new.take().await).await;
    assert_eq!(old.number(VERSION).await, 2);
    old.nobody_has_it().await;
    old.rebuild().await;
    old.take().await.step().await.unwrap();
    old.nobody_has_it().await;
    work(&mut *old.take().await).await;
    assert_eq!(old.number(states).await, 1);
}

#[sqlx::test]
async fn a_rebuild_ends_while_records_are_added(db: PgPool) {
    let project = project::<1, 0>(&db, 1000).await;
    let mut indexer = project.take().await;
    for _ in 0..4 {
        project.edit(Edit::Add).await;
        indexer.step().await.unwrap();
    }
    assert_eq!(project.number(IS_READY).await, 1);
    work(&mut indexer).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
}

/// Somebody still reads the place that must be emptied. Others can read meanwhile.
#[sqlx::test]
async fn a_slow_reader_does_not_stop_others(db: PgPool) {
    let project = project::<1, 0>(&db, 100).await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    let read = "SELECT count(*) FROM town.entry";
    let mut slow = db.begin().await.unwrap();
    sqlx::query(read).execute(&mut *slow).await.unwrap();
    project.rebuild().await;
    let step = tokio::spawn(async move { (indexer.step().await, indexer) });
    // Others read while the worker waits for the slow one.
    let mut slowest = Duration::ZERO;
    while !step.is_finished() {
        let begin = Instant::now();
        project.number(read).await;
        slowest = slowest.max(begin.elapsed());
    }
    assert!(slowest < Duration::from_secs(3), "{slowest:?}");
    assert_eq!(project.number(IS_READY).await, 0);
    slow.commit().await.unwrap();
    let (has_worked, mut indexer) = step.await.unwrap();
    assert!(has_worked.is_ok());
    work_until_ready(&project, &mut indexer).await;
}

/// After a locked table, the next try comes a few seconds later.
async fn work_until_ready(project: &Project, indexer: &mut Indexer) {
    let begin = Instant::now();
    while project.number(IS_READY).await == 0 {
        assert!(begin.elapsed() < Duration::from_secs(20));
        work(indexer).await;
        sleep(Duration::from_millis(50)).await;
    }
}

/// The unfinished place must not be used, although it cannot be emptied now.
#[sqlx::test]
async fn a_locked_rebuild_that_missed_changes_starts_again(db: PgPool) {
    let project = project::<1, 0>(&db, 3000).await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    project.rebuild().await;
    let has_begun =
        "SELECT count(*) FROM kernel.index_state WHERE after_id >= 1000 AND building = 1";
    while project.number(has_begun).await == 0 {
        assert!(indexer.step().await.unwrap());
    }
    project
        .sql(
            "UPDATE kernel.reader SET state = 'must_rebuild';
             UPDATE town.person SET name = 'Missed' WHERE id = 5",
        )
        .await;
    let mut other = db.begin().await.unwrap();
    sqlx::query("LOCK TABLE town.entry_1 IN ACCESS SHARE MODE")
        .execute(&mut *other)
        .await
        .unwrap();
    work(&mut indexer).await;
    assert_eq!(project.number(IS_READY).await, 0);
    assert_eq!(project.number(DIFFERENT).await, 1);
    other.commit().await.unwrap();
    work_until_ready(&project, &mut indexer).await;
    assert_eq!(
        project
            .number("SELECT slot::bigint FROM kernel.index_state")
            .await,
        1
    );
    assert_eq!(project.number(DIFFERENT).await, 0);
}

/// PostgreSQL cleans up a table, or a backup reads it. That can take hours, and edits go on.
#[sqlx::test]
async fn edits_do_not_wait_for_a_locked_table(db: PgPool) {
    let project = project::<1, 0>(&db, 1000).await;
    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
    for lock in [
        // The next place cannot be examined, and so it cannot be read yet.
        "LOCK TABLE town.entry_1 IN SHARE UPDATE EXCLUSIVE MODE",
        // The next place cannot be emptied.
        "LOCK TABLE town.entry_0 IN ACCESS SHARE MODE",
    ] {
        let mut other = db.begin().await.unwrap();
        sqlx::query(lock).execute(&mut *other).await.unwrap();
        project.rebuild().await;
        let mut slowest = Duration::ZERO;
        for id in 1..=16 {
            project.edit(Edit::Rename(id)).await;
            slowest = slowest.max(project.wait_for(DIFFERENT, 0).await);
            sleep(Duration::from_millis(300)).await;
        }
        assert_eq!(project.number(IS_READY).await, 0, "{lock}");
        assert!(slowest < Duration::from_secs(2), "{lock}: {slowest:?}");
        other.commit().await.unwrap();
        project.wait_for(IS_READY, 1).await;
        assert_eq!(project.number(DIFFERENT).await, 0);
    }
}

#[sqlx::test]
async fn killed_workers_lose_nothing(db: PgPool) {
    let project = project::<1, 0>(&db, 20_000).await;
    let mut kills = 0;
    let building = "SELECT count(*) FROM kernel.index_state WHERE building IS NOT NULL";
    let began = "SELECT coalesce((extract(epoch FROM began_at) * 1000000)::bigint, 0)
        FROM kernel.index_state";
    let mut same_rebuild = 0;
    let mut last = 0;
    while kills < 20 {
        if project.number(IS_READY).await == 1 {
            project.rebuild().await;
        }
        let worker = project.start();
        project.wait_for(building, 1).await;
        project.edit(Edit::Rename(kills * 1000 + 7)).await;
        project.edit(Edit::Add).await;
        project.edit(Edit::Remove(kills * 1000 + 8)).await;
        sleep(Duration::from_millis(17 * (kills.unsigned_abs() % 5))).await;
        drop(worker);
        project.nobody_has_it().await;
        let now = project.number(began).await;
        if now > 0 {
            kills += 1;
            same_rebuild += i32::from(now == last);
            last = now;
        }
    }
    // Most rebuilds were continued, and not started again.
    assert!(same_rebuild >= 5, "{same_rebuild}");
    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
    project.wait_for(DIFFERENT, 0).await;
}

#[sqlx::test]
async fn a_rebuild_writes_each_record_once(db: PgPool) {
    let project = project::<1, 0>(&db, 2300).await;
    for _ in 0..10 {
        if !project.take().await.step().await.unwrap() {
            break;
        }
        project.nobody_has_it().await;
        let status = project.database.indexes().await.unwrap().remove(0);
        let is_ready = project.number(IS_READY).await == 1;
        let expected = if is_ready { "ready" } else { "building" };
        assert_eq!(status.state, expected);
    }
    let written = "SELECT sum(people)::bigint FROM town.write";
    assert_eq!(project.number(written).await, 2300);
    assert_eq!(
        project
            .number("SELECT written FROM kernel.index_state")
            .await,
        2300
    );
    assert_eq!(project.number(DIFFERENT).await, 0);
}

/// 5,000 people live in the street. An edit does not wait for all of them.
#[sqlx::test]
async fn an_edit_comes_before_many_others(db: PgPool) {
    let project = project::<1, 0>(&db, 10_000).await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    let waiting = async || {
        let status = project.database.indexes().await.unwrap().remove(0);
        status.waiting
    };
    assert_eq!(waiting().await, 0);
    let renamed = "SELECT count(*) FROM town.entry WHERE name LIKE 'Person 9999!%'";

    // In the same step as the large change, although all others have lower IDs.
    project.edit(Edit::RenameStreet(2)).await;
    project.edit(Edit::Rename(9999)).await;
    assert!(indexer.step().await.unwrap());
    assert_eq!(project.number(renamed).await, 1);
    let first = waiting().await;
    assert!((4000..5000).contains(&first), "{first}");

    // After it, and one more large change. Nobody waits twice.
    project.edit(Edit::RenameStreet(2)).await;
    project.edit(Edit::Rename(9999)).await;
    assert!(indexer.step().await.unwrap());
    let renamed = "SELECT count(*) FROM town.entry WHERE name LIKE 'Person 9999!! %'";
    assert_eq!(project.number(renamed).await, 1);
    let second = waiting().await;
    assert!((4000..5000).contains(&second), "{second}");

    // Another worker goes on. A rebuild begins and ends meanwhile.
    drop(indexer);
    project.nobody_has_it().await;
    project.rebuild().await;
    let mut indexer = project.take().await;
    assert!(indexer.step().await.unwrap());
    assert!(waiting().await < second);
    work(&mut indexer).await;
    assert_eq!(waiting().await, 0);
    assert_eq!(project.number(DIFFERENT).await, 0);

    // Without a rebuild, it does not stop before the end either.
    project.edit(Edit::RenameStreet(1)).await;
    work(&mut indexer).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
}

/// Both places get a large change during a rebuild, also the records that it has written already.
#[sqlx::test]
async fn a_large_change_during_a_rebuild(db: PgPool) {
    let project = project::<1, 0>(&db, 4000).await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    project.rebuild().await;
    let after = "SELECT after_id FROM kernel.index_state WHERE building IS NOT NULL";
    let has_begun =
        "SELECT count(*) FROM kernel.index_state WHERE after_id >= 1500 AND building = 1";
    while project.number(has_begun).await == 0 {
        assert!(indexer.step().await.unwrap());
    }
    assert!(project.number(after).await < 3000);
    project.edit(Edit::RenameStreet(1)).await;
    work(&mut indexer).await;
    assert_eq!(
        project
            .number("SELECT slot::bigint FROM kernel.index_state")
            .await,
        1
    );
    assert_eq!(project.number(DIFFERENT).await, 0);
    let old = "SELECT count(*) FROM town.entry WHERE slot = 0 AND name LIKE '%Long Street!'";
    assert_eq!(project.number(old).await, 2000);
}

/// Before the first build, there is nothing to correct.
#[sqlx::test]
async fn a_large_change_before_the_first_build(db: PgPool) {
    let project = project::<1, 0>(&db, 3000).await;
    // The reader is up to date, but the build has not begun.
    let mut indexer = project.take().await;
    indexer.step().await.unwrap();
    project
        .sql(
            "UPDATE kernel.index_state
             SET building = NULL, building_version = NULL, began_at = NULL, after_id = 0",
        )
        .await;
    project.edit(Edit::RenameStreet(1)).await;
    indexer.step().await.unwrap();
    let list = "SELECT count(*) FROM kernel.index_record";
    assert_eq!(project.number(list).await, 0);
    work(&mut indexer).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
}

#[sqlx::test]
async fn killed_workers_forget_nobody(db: PgPool) {
    let project = project::<1, 0>(&db, 20_000).await;
    let list = "SELECT count(*) FROM kernel.index_record";
    let worker = project.start();
    project.wait_for(IS_READY, 1).await;
    drop(worker);
    project.nobody_has_it().await;
    let mut stopped_early = 0;
    for n in 0..20_u64 {
        let person = i64::try_from(n * 900 + 3).unwrap();
        project.edit(Edit::RenameStreet(1 + person % 2)).await;
        project.edit(Edit::Rename(person)).await;
        let worker = project.start();
        let has_list = "SELECT count(*) FROM (SELECT FROM kernel.index_record LIMIT 1) t";
        project.wait_for(has_list, 1).await;
        sleep(Duration::from_millis(11 * (n % 7))).await;
        drop(worker);
        project.nobody_has_it().await;
        stopped_early += i32::from(project.number(list).await > 0);
    }
    assert!(stopped_early >= 5, "{stopped_early}");
    let _worker = project.start();
    project.wait_for(DIFFERENT, 0).await;
    project.wait_for(list, 0).await;
}

/// The first reader of a new place must not wait for the service of PostgreSQL that does this.
#[sqlx::test]
async fn a_new_place_has_statistics(db: PgPool) {
    let project = project::<1, 0>(&db, 3000).await;
    project
        .sql(
            "ALTER TABLE town.entry_0 SET (autovacuum_enabled = false);
             ALTER TABLE town.entry_1 SET (autovacuum_enabled = false)",
        )
        .await;
    let mut indexer = project.take().await;
    let known = "SELECT reltuples::bigint FROM pg_class c, kernel.index_state s
        WHERE c.oid = ('town.entry_' || s.slot)::regclass";
    for _ in 0..2 {
        work(&mut indexer).await;
        assert_eq!(project.number(known).await, 3000);
        project.rebuild().await;
    }
}

#[sqlx::test]
async fn a_worker_that_lost_the_index_cannot_write(db: PgPool) {
    let project = project::<1, 0>(&db, 10).await;
    let mut first = project.take().await;
    work(&mut first).await;
    project.edit(Edit::Rename(1)).await;
    // The first worker is stuck before its write.
    let mut stuck = db.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1)")
        .execute(&mut *stuck)
        .await
        .unwrap();
    let step = tokio::spawn(async move { first.step().await });
    let waits = "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND NOT granted
        AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
    project.wait_for(waits, 1).await;
    project.cut_off().await;
    let _second = project.take().await;
    stuck.commit().await.unwrap();
    let result = step.await.unwrap();
    let is_refused = matches!(result, Err(ReaderError::Command(CommandError::Conflict(_))));
    assert!(is_refused, "{result:?}");
    assert_eq!(project.number(DIFFERENT).await, 1);
}

#[sqlx::test]
async fn the_old_place_stays_for_a_while(db: PgPool) {
    let project = project::<1, 1500>(&db, 100).await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    project.rebuild().await;
    work(&mut indexer).await;
    // The first place was never left, but nobody knows that.
    let both = "SELECT count(DISTINCT slot) FROM town.entry";
    assert_eq!(project.number(both).await, 1);
    sleep(Duration::from_millis(1600)).await;
    work(&mut indexer).await;
    assert_eq!(project.number(both).await, 2);

    // Neither an operator nor missed changes can empty it at once.
    let left = "SELECT count(*) FROM town.entry WHERE slot = 0";
    project.rebuild().await;
    work(&mut indexer).await;
    assert_eq!(project.number(left).await, 100);
    drop(indexer);
    project.nobody_has_it().await;
    project
        .sql(
            "UPDATE kernel.index_state SET wanted = false, switched_at = now();
              INSERT INTO town.person (name, street_id) VALUES ('Missed', 1);
              UPDATE kernel.reader SET state = 'must_rebuild'",
        )
        .await;
    let mut indexer = project.take().await;
    work(&mut indexer).await;
    assert_eq!(project.number(left).await, 100);
    assert_eq!(project.number(DIFFERENT).await, 1);
    sleep(Duration::from_millis(1600)).await;
    work(&mut indexer).await;
    assert_eq!(project.number(DIFFERENT).await, 0);
}

#[sqlx::test]
async fn a_broken_index_can_be_read_and_goes_on_later(db: PgPool) {
    let project = project::<1, 0>(&db, 1000).await;
    let _worker = project.start();
    project.wait_for(IS_READY, 1).await;
    project
        .sql("INSERT INTO town.broken VALUES ('order')")
        .await;
    project.rebuild().await;
    let building = "SELECT count(*) FROM kernel.index_state WHERE building IS NOT NULL";
    project.wait_for(building, 1).await;
    sleep(Duration::from_millis(500)).await;
    assert_eq!(project.number(building).await, 1);
    assert_eq!(project.number(DIFFERENT).await, 0);
    let status = project.database.indexes().await.unwrap().remove(0);
    assert_eq!((&*status.state, status.written), ("rebuilding", Some(0)));
    project.sql("UPDATE town.broken SET how = 'write'").await;
    project.edit(Edit::Rename(1)).await;
    sleep(Duration::from_millis(1500)).await;
    assert_eq!(project.number(DIFFERENT).await, 1);
    project.sql("TRUNCATE town.broken").await;
    project.wait_for(IS_READY, 1).await;
    project.wait_for(DIFFERENT, 0).await;
}

/// Run it with
/// `cargo test --release -p ecomminux-worker --test indexes -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn the_engine_is_fast(db: PgPool) {
    let project = project::<1, 0>(&db, 100_000).await;
    let mut indexer = project.take().await;
    indexer.step().await.unwrap();
    let mut steps = Vec::new();
    loop {
        let begin = Instant::now();
        if !indexer.step().await.unwrap() {
            break;
        }
        steps.push(begin.elapsed());
    }
    let mut writes = Vec::new();
    for first in (1..100_000).step_by(500) {
        let write = WriteEntries {
            slot: project.database.index_slot::<Search<1, 0>>().await.unwrap(),
            people: (first..first + 500).collect(),
            version: 1,
        };
        let begin = Instant::now();
        project.database.execute(&TEST, &write).await.unwrap();
        writes.push(begin.elapsed());
    }
    let mut reads = Vec::new();
    for _ in 0..1000 {
        let begin = Instant::now();
        project.database.index_slot::<Search<1, 0>>().await.unwrap();
        reads.push(begin.elapsed());
    }
    println!("100,000 records: {:?}", steps.iter().sum::<Duration>());
    for (name, mut times) in [
        ("step", steps),
        ("write alone", writes),
        ("find the place", reads),
    ] {
        times.sort();
        println!("{name}: middle {:?}", times[times.len() / 2]);
    }
}
