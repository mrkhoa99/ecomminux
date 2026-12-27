//! The change log on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, Reader, ReaderError};
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::postgres::PgPool;
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::sleep;

/// How often the reader must stop while others write.
const KILLS: u32 = 50;

static TEST: Caller = Caller::system("test");

const ITEM: &str = "catalog.item";
const NEVER: Duration = Duration::from_secs(3600);

async fn start_program(db: &PgPool) {
    let registry = Registry::new(vec![]).unwrap();
    let status = Status::new(&registry);
    set_up(&registry, &db.connect_options(), &status)
        .await
        .unwrap();
}

/// 50 items, and the table `received` for the work of a reader.
async fn prepare(db: &PgPool) -> Database {
    start_program(db).await;
    sqlx::raw_sql(
        "CREATE TABLE item (id bigint PRIMARY KEY, edits bigint NOT NULL DEFAULT 0);
         INSERT INTO item SELECT generate_series(1, 50);
         CREATE TABLE edit (record_id bigint, number bigint, transaction xid8);
         CREATE TABLE received (position bigint GENERATED ALWAYS AS IDENTITY,
             id bigint PRIMARY KEY, record_id bigint);",
    )
    .execute(db)
    .await
    .unwrap();
    Database::new(
        (*db.connect_options()).clone(),
        &Registry::new(vec![]).unwrap(),
    )
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

/// Edits items in the given order. It can wait at the end, with its changes not yet saved.
#[derive(Default)]
struct Edit {
    ids: Vec<i64>,
    fail: bool,
    wait: Duration,
    /// Tells the test that the changes are made, and then waits for the test.
    meet: Option<[Arc<Notify>; 2]>,
}

fn edit(ids: &[i64]) -> Edit {
    Edit {
        ids: ids.to_vec(),
        ..Edit::default()
    }
}

impl Command for Edit {
    const NAME: &'static str = "catalog.edit";
    const ACCESS: Access = Access::Public;
    const LIMIT: Duration = Duration::from_secs(20);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for id in &self.ids {
            // Remembers the real order of the edits, to compare with the log.
            sqlx::query(
                "WITH edited AS (UPDATE item SET edits = edits + 1 WHERE id = $1 RETURNING edits)
                 INSERT INTO edit SELECT $1, edits, pg_current_xact_id() FROM edited",
            )
            .bind(id)
            .execute(tx.db())
            .await?;
            tx.record(ITEM, *id, "edited");
        }
        if let Some([made, go]) = &self.meet {
            made.notify_one();
            go.notified().await;
        }
        sleep(self.wait).await;
        if self.fail {
            return Err(CommandError::Conflict("on purpose"));
        }
        Ok(())
    }
}

/// The work of a reader. The primary key of `received` makes a repeated entry fail.
struct Receive(Vec<Change>);

impl Command for Receive {
    const NAME: &'static str = "test.receive";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for change in &self.0 {
            sqlx::query("INSERT INTO received (id, record_id) VALUES ($1, $2)")
                .bind(change.id)
                .bind(change.record_id)
                .execute(tx.db())
                .await?;
        }
        tx.nothing_to_record();
        Ok(())
    }
}

async fn open(database: &Database, name: &'static str) -> Reader {
    let start = Instant::now();
    loop {
        if let Some(reader) = database.reader(name, &[]).await.unwrap() {
            return reader;
        }
        // PostgreSQL needs a moment to notice that the last copy is gone.
        assert!(start.elapsed() < Duration::from_secs(10));
        sleep(Duration::from_millis(5)).await;
    }
}

/// A new reader that has nothing to load.
async fn follow(database: &Database, name: &'static str) -> Reader {
    let mut reader = open(database, name).await;
    reader.begin_rebuild().await.unwrap();
    reader.finish_rebuild().await.unwrap();
    reader
}

/// Takes and finishes everything, and returns the record IDs.
async fn take(reader: &mut Reader, limit: u32) -> Vec<i64> {
    let mut ids = Vec::new();
    loop {
        let batch = reader.next(limit).await.unwrap();
        if batch.is_empty() {
            return ids;
        }
        assert!(batch.changes().len() <= limit as usize);
        ids.extend(batch.changes().iter().map(|change| change.record_id));
        reader.finish(&batch).await.unwrap();
    }
}

#[sqlx::test]
async fn an_entry_is_saved_with_its_change_or_not_at_all(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "search").await;
    let before = SystemTime::now() - Duration::from_secs(60);
    database.execute(&TEST, &edit(&[2, 1])).await.unwrap();
    let failing = Edit {
        fail: true,
        ..edit(&[3])
    };
    database.execute(&TEST, &failing).await.unwrap_err();

    let batch = reader.next(10).await.unwrap();
    let ids: Vec<_> = batch.changes().iter().map(|c| c.record_id).collect();
    assert_eq!(ids, [2, 1]);
    let change = &batch.changes()[0];
    assert_eq!((&*change.kind, &*change.action), (ITEM, "edited"));
    assert!(change.saved_at > before && change.saved_at < before + 2 * NEVER);
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 2);
}

#[sqlx::test]
async fn a_command_that_forgets_to_record_fails(db: PgPool) {
    /// Changes an item and says nothing, alone or around another command.
    struct Forgets;
    impl Command for Forgets {
        const NAME: &'static str = "test.forgets";
        const ACCESS: Access = Access::Public;
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            sqlx::raw_sql("UPDATE item SET edits = 100 WHERE id = 1")
                .execute(tx.db())
                .await?;
            Ok(())
        }
    }
    struct Outer {
        nested: bool,
        record_first: bool,
    }
    impl Command for Outer {
        const NAME: &'static str = "test.outer";
        const ACCESS: Access = Access::Public;
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            if self.record_first {
                tx.record(ITEM, 1, "edited");
            }
            if self.nested {
                tx.run(&Forgets).await
            } else {
                tx.run(&edit(&[2])).await
            }
        }
    }
    let database = prepare(&db).await;
    let mut errors = vec![database.execute(&TEST, &Forgets).await.unwrap_err()];
    for record_first in [false, true] {
        let outer = Outer {
            nested: true,
            record_first,
        };
        errors.push(database.execute(&TEST, &outer).await.unwrap_err());
    }
    for error in errors {
        assert_eq!(error.kind(), "internal");
        assert!(format!("{error:?}").contains("test.forgets"), "{error:?}");
    }
    assert_eq!(number(&db, "SELECT sum(edits)::bigint FROM item").await, 0);
    // The nested command has said what changed, and that is enough.
    let outer = Outer {
        nested: false,
        record_first: false,
    };
    database.execute(&TEST, &outer).await.unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 1);
}

#[sqlx::test]
async fn a_slow_command_is_not_missed_and_delays_nobody(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "search").await;
    let [made, go] = [Arc::new(Notify::new()), Arc::new(Notify::new())];
    let slow = Edit {
        meet: Some([Arc::clone(&made), Arc::clone(&go)]),
        ..edit(&[1])
    };
    let slow = tokio::spawn({
        let database = database.clone();
        async move { database.execute(&TEST, &slow).await }
    });
    made.notified().await;
    // The slow command is still open. Another one, on another record, does not wait for it.
    let quick = edit(&[2]);
    tokio::time::timeout(Duration::from_secs(5), database.execute(&TEST, &quick))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(take(&mut reader, 10).await, [2]);
    go.notify_one();
    slow.await.unwrap().unwrap();
    assert_eq!(take(&mut reader, 10).await, [1]);
    assert_eq!(take(&mut reader, 10).await, [0; 0]);
}

#[sqlx::test]
async fn an_open_log_entry_does_not_block_other_commands(db: PgPool) {
    prepare(&db).await;
    // A command that has written its entry and has not saved yet.
    let mut open = db.begin().await.unwrap();
    sqlx::raw_sql("INSERT INTO kernel.change (kind, record_id, action) VALUES ('a.b', 1, 'c')")
        .execute(&mut *open)
        .await
        .unwrap();
    let database = Database::new(
        (*db.connect_options()).clone(),
        &Registry::new(vec![]).unwrap(),
    );
    let mut reader = follow(&database, "search").await;
    tokio::time::timeout(Duration::from_secs(5), database.execute(&TEST, &edit(&[2])))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(take(&mut reader, 10).await, [2]);
    open.commit().await.unwrap();
    assert_eq!(take(&mut reader, 10).await, [1]);
}

#[sqlx::test]
async fn edits_of_one_record_arrive_in_the_order_of_saving(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "search").await;
    // B starts first and gets the lower transaction ID, but edits item 1 after A.
    let mut b = db.begin().await.unwrap();
    let entry =
        "INSERT INTO kernel.change (kind, record_id, action) VALUES ('catalog.item', 1, $1)";
    sqlx::raw_sql("UPDATE item SET edits = 1 WHERE id = 2")
        .execute(&mut *b)
        .await
        .unwrap();
    database.execute(&TEST, &edit(&[1])).await.unwrap();
    sqlx::raw_sql("UPDATE item SET edits = 2 WHERE id = 1")
        .execute(&mut *b)
        .await
        .unwrap();
    sqlx::query(entry)
        .bind("second")
        .execute(&mut *b)
        .await
        .unwrap();
    b.commit().await.unwrap();
    let batch = reader.next(10).await.unwrap();
    let actions: Vec<_> = batch.changes().iter().map(|c| &*c.action).collect();
    assert_eq!(actions, ["edited", "second"]);
}

#[sqlx::test]
async fn small_batches_give_everything_once(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "search").await;
    let ids: Vec<i64> = (1..=20).collect();
    for limit in [1, 5, 7, 20, 21] {
        for part in ids.chunks(3) {
            database.execute(&TEST, &edit(part)).await.unwrap();
        }
        assert_eq!(take(&mut reader, limit).await, ids, "{limit}");
    }
    // 0 cannot mean "nothing is left".
    database.execute(&TEST, &edit(&[1, 2])).await.unwrap();
    assert_eq!(take(&mut reader, 1).await, [1, 2]);
    database.execute(&TEST, &edit(&[1, 2])).await.unwrap();
    assert_eq!(reader.next(0).await.unwrap().changes().len(), 1);
}

#[sqlx::test]
async fn an_unfinished_batch_comes_again_with_the_same_ids(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "webhook").await;
    database.execute(&TEST, &edit(&[1, 2, 3])).await.unwrap();
    let first = reader.next(2).await.unwrap();
    reader.finish(&first).await.unwrap();
    let batch = reader.next(2).await.unwrap();
    drop(reader); // As if the program stopped before `finish`.
    let mut reader = open(&database, "webhook").await;
    let again = reader.next(2).await.unwrap();
    assert_eq!(again.changes(), batch.changes());
    assert_eq!(again.changes()[0].record_id, 3);

    // A command that fails does not move the reader either.
    let failing = Edit {
        fail: true,
        ..edit(&[4])
    };
    reader.finish_with(&again, &failing).await.unwrap_err();
    let again = reader.next(2).await.unwrap();
    assert_eq!(again.changes(), batch.changes());
    reader.finish(&again).await.unwrap();
    // The same batch twice is a mistake, and it must not move the reader over other entries.
    let error = reader.finish(&again).await.unwrap_err();
    assert!(matches!(
        error,
        ReaderError::Command(CommandError::Conflict(_))
    ));
}

#[sqlx::test]
async fn one_copy_works_at_a_time_and_readers_are_independent(db: PgPool) {
    let database = prepare(&db).await;
    let mut search = follow(&database, "search").await;
    let mut cache = follow(&database, "cache").await;
    assert!(database.reader("search", &[]).await.unwrap().is_none());
    database.execute(&TEST, &edit(&[1, 2])).await.unwrap();
    // `search` stops in the middle, and `cache` continues.
    let batch = search.next(1).await.unwrap();
    assert_eq!(take(&mut cache, 10).await, [1, 2]);

    let state = |status: Vec<ecomminux_kernel::change::ReaderStatus>| {
        let one = |s: ecomminux_kernel::change::ReaderStatus| (s.name, s.waiting);
        status.into_iter().map(one).collect::<Vec<_>>()
    };
    let readers = state(database.readers().await.unwrap());
    assert_eq!(readers, [("cache".into(), 0), ("search".into(), 2)]);
    search.finish(&batch).await.unwrap();
    let readers = database.readers().await.unwrap();
    assert_eq!((readers[1].waiting, &*readers[1].state), (1, "following"));
    assert!(readers[1].oldest_seconds.is_some_and(|age| age < 60));
    assert_eq!(readers[0].oldest_seconds, None);

    drop(search);
    let mut next = open(&database, "search").await;
    assert_eq!(take(&mut next, 10).await, [2]);
}

#[sqlx::test]
async fn a_copy_that_lost_its_lock_cannot_move_the_reader(db: PgPool) {
    let database = prepare(&db).await;
    let mut old = follow(&database, "search").await;
    database.execute(&TEST, &edit(&[1, 2])).await.unwrap();
    let batch = old.next(1).await.unwrap();
    kill_reader(&db).await;
    let mut new = open(&database, "search").await;
    assert_eq!(take(&mut new, 10).await, [1, 2]);
    // The old copy does not know yet, and its work must not be saved.
    let work = Receive(batch.changes().to_vec());
    let error = old.finish_with(&batch, &work).await.unwrap_err();
    assert!(matches!(
        error,
        ReaderError::Command(CommandError::Conflict(_))
    ));
    assert_eq!(number(&db, "SELECT count(*) FROM received").await, 0);
    let error = old.next(1).await.unwrap_err();
    assert_eq!(
        error,
        CommandError::Temporary(Temporary::Unavailable).into()
    );
}

async fn kill_reader(db: &PgPool) {
    sqlx::raw_sql(
        "SELECT pg_terminate_backend(pid) FROM pg_locks WHERE locktype = 'advisory'
             AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn twenty_writers_and_a_killed_reader_lose_nothing(db: PgPool) {
    let database = prepare(&db).await;
    drop(follow(&database, "search").await);

    let kills = Arc::new(AtomicU32::new(0));
    let begin = Instant::now();
    let mut writers = JoinSet::new();
    for writer in 0..20_u64 {
        let (database, kills) = (database.clone(), Arc::clone(&kills));
        writers.spawn(async move {
            let mut random = writer + 1;
            let mut next = move |below: u64| {
                random = random
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                (random >> 33) % below
            };
            // On a slow computer the reader stops less often, so they go on until it was enough. If it never is, the
            // test must still end.
            let is_enough = || {
                kills.load(Ordering::SeqCst) >= KILLS || begin.elapsed() > Duration::from_secs(120)
            };
            let mut round = 0;
            while round < 350 || !is_enough() {
                round += 1;
                // Sorted, so that commands do not stop each other in a deadlock.
                let ids: BTreeSet<_> = (0..=next(3)).map(|_| next(50) as i64 + 1).collect();
                let edit = Edit {
                    ids: ids.into_iter().collect(),
                    fail: next(8) == 0,
                    wait: Duration::from_millis(if next(10) == 0 { next(20) } else { 0 }),
                    meet: None,
                };
                let result = database.execute(&TEST, &edit).await;
                assert_eq!(result.is_err(), edit.fail, "{result:?}");
            }
        });
    }

    // The reader stops at a random point, again and again: its task ends, or its connection.
    let writing = Arc::new(AtomicBool::new(true));
    let read = |writing: Arc<AtomicBool>, database: Database| async move {
        let mut reader = open(&database, "search").await;
        loop {
            let last = !writing.load(Ordering::SeqCst);
            let batch = reader.next(20).await?;
            if batch.is_empty() {
                if last {
                    return Ok::<_, ReaderError>(());
                }
                sleep(Duration::from_millis(1)).await;
                continue;
            }
            let work = Receive(batch.changes().to_vec());
            reader.finish_with(&batch, &work).await?;
        }
    };
    let killer = tokio::spawn({
        let (db, database) = (db.clone(), database.clone());
        let (writing, kills) = (Arc::clone(&writing), Arc::clone(&kills));
        async move {
            while writing.load(Ordering::SeqCst) {
                let task = tokio::spawn(read(Arc::clone(&writing), database.clone()));
                let kill = kills.fetch_add(1, Ordering::SeqCst);
                sleep(Duration::from_millis(u64::from(20 + kill * 7 % 31))).await;
                if kill % 2 == 0 {
                    task.abort();
                    let _ = task.await;
                } else {
                    // It may still be waiting for the lock, so one attempt is not always enough.
                    while !task.is_finished() {
                        kill_reader(&db).await;
                        sleep(Duration::from_millis(2)).await;
                    }
                }
            }
        }
    });
    while let Some(result) = writers.join_next().await {
        result.unwrap();
    }
    writing.store(false, Ordering::SeqCst);
    killer.await.unwrap();
    read(writing, database).await.unwrap();

    assert!(kills.load(Ordering::SeqCst) >= KILLS, "{kills:?}");
    let saved = number(&db, "SELECT count(*) FROM edit").await;
    assert!(saved >= 10_000, "{saved}");
    let received = "SELECT count(*) FROM received JOIN kernel.change USING (id, record_id)";
    assert_eq!(number(&db, received).await, saved);
    assert_eq!(number(&db, "SELECT count(*) FROM received").await, saved);
    // The nth entry of a record must come from the command that made its nth edit.
    let wrong = "SELECT count(*) FROM (
            SELECT r.record_id, c.transaction,
                row_number() OVER (PARTITION BY r.record_id ORDER BY r.position) AS number
            FROM received r JOIN kernel.change c USING (id)
        ) got JOIN edit USING (record_id, number) WHERE got.transaction <> edit.transaction";
    assert_eq!(number(&db, wrong).await, 0);
}

#[sqlx::test]
async fn a_reader_that_missed_removed_entries_must_rebuild(db: PgPool) {
    let database = prepare(&db).await;
    let mut done = follow(&database, "done").await;
    let mut behind = follow(&database, "behind").await;
    let mut middle = follow(&database, "middle").await;
    let mut other = database
        .reader("other", &["order.order"])
        .await
        .unwrap()
        .unwrap();
    other.begin_rebuild().await.unwrap();
    other.finish_rebuild().await.unwrap();
    database.execute(&TEST, &edit(&[1, 2, 3])).await.unwrap();
    take(&mut done, 10).await;
    let batch = middle.next(2).await.unwrap();
    middle.finish(&batch).await.unwrap();
    let unfinished = behind.next(2).await.unwrap();

    assert_eq!(database.remove_old_changes(NEVER).await, Ok(0));
    // Only the two entries that `middle` has finished are old.
    sqlx::raw_sql(
        "UPDATE kernel.change SET saved_at = saved_at - interval '2 h' WHERE record_id < 3",
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(database.remove_old_changes(NEVER).await, Ok(2));
    assert_eq!(take(&mut middle, 10).await, [3]);
    assert_eq!(take(&mut done, 10).await, [0; 0]);
    assert_eq!(take(&mut other, 10).await, [0; 0]);
    assert_eq!(behind.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    // The work of a batch from before the removal is not saved either.
    let work = Receive(unfinished.changes().to_vec());
    behind.finish_with(&unfinished, &work).await.unwrap_err();
    assert_eq!(number(&db, "SELECT count(*) FROM received").await, 0);

    // Opening it again does not hide the gap. A rebuild does close it.
    drop(behind);
    let mut behind = open(&database, "behind").await;
    assert_eq!(behind.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    behind.begin_rebuild().await.unwrap();
    database.execute(&TEST, &edit(&[4])).await.unwrap(); // while the reader loads the data
    behind.finish_rebuild().await.unwrap();
    assert_eq!(take(&mut behind, 10).await, [4]);
}

#[sqlx::test]
async fn an_unfinished_rebuild_must_start_again(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = open(&database, "search").await;
    assert_eq!(reader.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    reader.begin_rebuild().await.unwrap();
    assert_eq!(reader.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    drop(reader);
    let mut reader = open(&database, "search").await;
    assert_eq!(reader.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    assert_eq!(reader.finish_rebuild().await, Err(ReaderError::MustRebuild));

    // Entries that are removed during the rebuild are missing afterwards.
    reader.begin_rebuild().await.unwrap();
    database.execute(&TEST, &edit(&[1])).await.unwrap();
    sleep(Duration::from_millis(5)).await;
    assert_eq!(database.remove_old_changes(Duration::ZERO).await, Ok(1));
    assert_eq!(reader.finish_rebuild().await, Err(ReaderError::MustRebuild));
}

#[sqlx::test]
async fn a_reader_gets_only_its_kinds_and_a_new_kind_needs_a_rebuild(db: PgPool) {
    struct Order;
    impl Command for Order {
        const NAME: &'static str = "order.place";
        const ACCESS: Access = Access::Public;
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            tx.record("order.order", 77, "placed");
            Ok(())
        }
    }
    let database = prepare(&db).await;
    let both: &[&str] = &[ITEM, "order.order"];
    let mut reader = database.reader("r", both).await.unwrap().unwrap();
    reader.begin_rebuild().await.unwrap();
    reader.finish_rebuild().await.unwrap();
    drop(reader);
    for (kinds, works) in [
        (both, true),
        (&["order.order"][..], true), // fewer
        (&["order.order"][..], true),
        (both, false), // more
        (&[][..], false),
    ] {
        let mut reader = loop {
            if let Some(reader) = database.reader("r", kinds).await.unwrap() {
                break reader;
            }
            sleep(Duration::from_millis(5)).await;
        };
        assert_eq!(reader.next(10).await.is_ok(), works, "{kinds:?}");
        if works {
            database.execute(&TEST, &edit(&[1])).await.unwrap();
            database.execute(&TEST, &Order).await.unwrap();
            let expected: &[i64] = if kinds.len() == 2 { &[1, 77] } else { &[77] };
            assert_eq!(take(&mut reader, 10).await, expected);
            // Entries of other kinds are passed over for good, and do not count as waiting.
            assert_eq!(database.readers().await.unwrap()[0].waiting, 0);
        }
    }
    database.remove_reader("r").await.unwrap();
    assert_eq!(database.readers().await.unwrap(), []);
    let missing = database.remove_reader("r").await;
    assert_eq!(missing, Err(CommandError::NotFound("reader")));
}

#[sqlx::test]
async fn a_restore_on_another_server_forces_a_rebuild(db: PgPool) {
    let database = prepare(&db).await;
    let mut reader = follow(&database, "search").await;
    database.execute(&TEST, &edit(&[1])).await.unwrap();
    start_program(&db).await; // the same server: nothing happens
    let batch = reader.next(10).await.unwrap();
    assert_eq!(batch.changes().len(), 1);

    // On the other server, the transaction IDs are from the future.
    sqlx::raw_sql(
        "UPDATE kernel.server SET identity = 1;
         UPDATE kernel.change SET transaction = '9000000000';
         UPDATE kernel.reader SET done = '8000000000:8000000000:';",
    )
    .execute(&db)
    .await
    .unwrap();
    start_program(&db).await;
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 0);
    assert_eq!(reader.next(10).await.unwrap_err(), ReaderError::MustRebuild);
    reader.finish(&batch).await.unwrap_err();
    reader.begin_rebuild().await.unwrap();
    reader.finish_rebuild().await.unwrap();
    database.execute(&TEST, &edit(&[5])).await.unwrap();
    assert_eq!(take(&mut reader, 10).await, [5]);
}

#[sqlx::test]
async fn a_reader_far_behind_catches_up_and_delays_nobody(db: PgPool) {
    let database = prepare(&db).await;
    let mut far = follow(&database, "far").await;
    let mut near = follow(&database, "near").await;
    sqlx::raw_sql(
        "INSERT INTO kernel.change (kind, record_id, action)
         SELECT 'catalog.item', n, 'edited' FROM generate_series(1, 100000) n",
    )
    .execute(&db)
    .await
    .unwrap();
    near.begin_rebuild().await.unwrap();
    near.finish_rebuild().await.unwrap();
    let catch_up = tokio::spawn(async move { take(&mut far, 500).await.len() });
    // While it catches up, a new change is saved and received within a second, each time.
    let mut rounds = 0;
    while !catch_up.is_finished() || rounds < 5 {
        let start = Instant::now();
        database.execute(&TEST, &edit(&[7])).await.unwrap();
        loop {
            let batch = near.next(10).await.unwrap();
            if !batch.is_empty() {
                near.finish(&batch).await.unwrap();
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
        rounds += 1;
        sleep(Duration::from_millis(20)).await;
    }
    assert!(catch_up.await.unwrap() >= 100_000);
}
