//! Commands on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ecomminux_kernel::command::{
    Command, CommandError, Database, Problems, Temporary, Tx, Version,
};
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::postgres::{PgConnectOptions, PgPool};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Barrier;
use tokio::task::JoinSet;

/// Two modules, `stock` and `orders`, with one table each.
async fn prepare(db: &PgPool) -> Database {
    let registry = Registry::new(vec![]).unwrap();
    let status = Status::new(&registry);
    set_up(&registry, &db.connect_options(), &status)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE SCHEMA stock; CREATE TABLE stock.taken (run bigint);
         CREATE SCHEMA orders; CREATE TABLE orders.line (run bigint);
         CREATE TABLE orders.note (id bigint PRIMARY KEY, version bigint NOT NULL DEFAULT 1,
             text text NOT NULL DEFAULT '', edits bigint NOT NULL DEFAULT 0);",
    )
    .execute(db)
    .await
    .unwrap();
    Database::new((*db.connect_options()).clone())
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

async fn rows(db: &PgPool) -> (i64, i64) {
    (
        number(db, "SELECT count(*) FROM stock.taken").await,
        number(db, "SELECT count(*) FROM orders.line").await,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Trouble {
    None,
    /// The command returns an error.
    Error,
    /// PostgreSQL returns an error.
    Sql,
    /// The connection ends.
    Kill,
}

async fn cause(trouble: Trouble, tx: &mut Tx) -> Result<(), CommandError> {
    let sql = match trouble {
        Trouble::None => return Ok(()),
        Trouble::Error => return Err(CommandError::Conflict("on purpose")),
        Trouble::Sql => "SELECT 1 / 0",
        Trouble::Kill => "SELECT pg_terminate_backend(pg_backend_pid())",
    };
    sqlx::raw_sql(sql).execute(tx.db()).await?;
    Ok(())
}

/// A command of the module `stock`.
struct TakeStock {
    run: i64,
    trouble: Trouble,
}

impl Command for TakeStock {
    const NAME: &'static str = "stock.take";
    type Output = ();

    fn validate(&self, problems: &mut Problems) {
        problems.check(self.run >= 0, "run", "too_small", "Enter 0 or more");
    }

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("INSERT INTO stock.taken VALUES ($1)")
            .bind(self.run)
            .execute(tx.db())
            .await?;
        tx.record("stock.item", self.run, "taken");
        cause(self.trouble, tx).await
    }
}

/// A command of the module `orders`. It takes stock twice and adds two lines, with trouble at step
/// 0 to 5, in the first `bad_attempts` attempts.
struct PlaceOrder {
    run: i64,
    trouble: Trouble,
    step: u32,
    bad_attempts: u32,
    attempts: AtomicU32,
}

impl PlaceOrder {
    fn new(run: i64, trouble: Trouble, step: u32) -> Self {
        Self {
            run,
            trouble,
            step,
            bad_attempts: u32::MAX,
            attempts: AtomicU32::new(0),
        }
    }
}

impl Command for PlaceOrder {
    const NAME: &'static str = "orders.place";
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let attempt = self.attempts.fetch_add(1, Ordering::Relaxed);
        let trouble = |step| {
            if step == self.step && attempt < self.bad_attempts {
                self.trouble
            } else {
                Trouble::None
            }
        };
        cause(trouble(0), tx).await?;
        for step in [1, 2] {
            let take = TakeStock {
                run: self.run,
                trouble: trouble(step),
            };
            tx.run(&take).await?;
        }
        for step in [3, 4] {
            sqlx::query("INSERT INTO orders.line VALUES ($1)")
                .bind(self.run)
                .execute(tx.db())
                .await?;
            cause(trouble(step), tx).await?;
        }
        tx.record("orders.order", self.run, "placed");
        cause(trouble(5), tx).await?;
        Ok(self.run)
    }
}

#[sqlx::test]
async fn commands_of_two_modules_are_saved_together(db: PgPool) {
    let database = prepare(&db).await;
    let order = PlaceOrder::new(7, Trouble::None, 0);
    assert_eq!(database.execute(&order).await, Ok(7));
    assert_eq!(rows(&db).await, (2, 2));
}

#[sqlx::test]
async fn a_failure_in_either_module_saves_nothing(db: PgPool) {
    let database = prepare(&db).await;
    for step in 0..=5 {
        for trouble in [Trouble::Error, Trouble::Sql, Trouble::Kill] {
            let result = database.execute(&PlaceOrder::new(1, trouble, step)).await;
            let kind = result.unwrap_err().kind();
            let expected = match trouble {
                Trouble::Error => "conflict",
                Trouble::Sql => "internal",
                _ => "temporary",
            };
            assert_eq!(kind, expected, "step {step}");
            assert_eq!(rows(&db).await, (0, 0), "step {step}");
        }
    }
}

#[sqlx::test]
async fn a_nested_command_checks_its_input_too(db: PgPool) {
    let database = prepare(&db).await;
    let order = PlaceOrder::new(-1, Trouble::None, 0);
    let error = database.execute(&order).await.unwrap_err();
    assert_eq!(error.kind(), "invalid_input");
    assert_eq!(rows(&db).await, (0, 0));
}

#[sqlx::test]
async fn invalid_input_is_refused_before_any_change(db: PgPool) {
    struct Bad;
    impl Command for Bad {
        const NAME: &'static str = "test.bad";
        type Output = ();
        fn validate(&self, problems: &mut Problems) {
            problems.check(false, "name", "required", "Enter a name");
            problems.check(false, "price", "too_small", "Enter 0 or more");
        }
        async fn run(&self, _: &mut Tx) -> Result<(), CommandError> {
            panic!("must not run")
        }
    }
    let error = prepare(&db).await.execute(&Bad).await.unwrap_err();
    let CommandError::Invalid(problems) = error else {
        panic!("{error:?}")
    };
    let fields: Vec<_> = problems.iter().map(|p| p.field.as_str()).collect();
    assert_eq!(fields, ["name", "price"]);
}

#[sqlx::test]
async fn ignored_errors_are_never_reported_as_saved(db: PgPool) {
    struct Ignores(Trouble);
    impl Command for Ignores {
        const NAME: &'static str = "test.ignores";
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            let first = TakeStock {
                run: 1,
                trouble: Trouble::None,
            };
            tx.run(&first).await?;
            if self.0 == Trouble::Sql {
                let _ = cause(Trouble::Sql, tx).await;
            } else {
                let take = TakeStock {
                    run: 2,
                    trouble: self.0,
                };
                let _ = tx.run(&take).await;
            }
            Ok(())
        }
    }
    let database = prepare(&db).await;
    for trouble in [Trouble::Sql, Trouble::Error] {
        let error = database.execute(&Ignores(trouble)).await.unwrap_err();
        assert_eq!(error.kind(), "internal");
        assert_eq!(error.to_string(), "internal error");
        assert!(format!("{error:?}").contains("ignored"), "{error:?}");
        assert_eq!(rows(&db).await, (0, 0));
    }
}

/// Passes bytes to PostgreSQL. When a client sends `COMMIT`, it cuts the connection for the numbers
/// in `cut`: before PostgreSQL sees the message, or after.
async fn proxy(server: &PgConnectOptions, cut: fn(u32) -> Option<bool>) -> PgConnectOptions {
    let target = (server.get_host().to_owned(), server.get_port());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let commits = Arc::new(AtomicU32::new(0));
    tokio::spawn(async move {
        loop {
            let (client, _) = listener.accept().await.unwrap();
            let server = TcpStream::connect(&target).await.unwrap();
            let commits = Arc::clone(&commits);
            tokio::spawn(async move {
                let (mut from_client, mut to_client) = client.into_split();
                let (mut from_server, mut to_server) = server.into_split();
                // After a cut, answers are dropped, but the client's connection stays open until
                // PostgreSQL is done. The test can then look at the data at once.
                let silent = Arc::new(AtomicBool::new(false));
                let is_silent = Arc::clone(&silent);
                let answers = tokio::spawn(async move {
                    let mut buffer = vec![0; 65536];
                    while let Ok(count @ 1..) = from_server.read(&mut buffer).await {
                        if !is_silent.load(Ordering::SeqCst)
                            && to_client.write_all(&buffer[..count]).await.is_err()
                        {
                            return;
                        }
                    }
                });
                let mut buffer = vec![0; 65536];
                while let Ok(count @ 1..) = from_client.read(&mut buffer).await {
                    let bytes = &buffer[..count];
                    let is_commit = bytes.windows(6).any(|part| part == b"COMMIT");
                    let cut = is_commit
                        .then(|| cut(commits.fetch_add(1, Ordering::Relaxed)))
                        .flatten();
                    if let Some(seen_by_server) = cut {
                        silent.store(true, Ordering::SeqCst);
                        if seen_by_server {
                            to_server.write_all(bytes).await.unwrap();
                            // Lets PostgreSQL finish before it notices the closed connection.
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                        answers.abort();
                        return;
                    }
                    if to_server.write_all(bytes).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    server.clone().host("127.0.0.1").port(port)
}

#[sqlx::test]
async fn a_connection_lost_while_saving_gives_an_unknown_result(db: PgPool) {
    prepare(&db).await;
    // The first COMMIT does not reach PostgreSQL. The second does, but its answer is lost.
    let through = proxy(&db.connect_options(), |commit| match commit {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    })
    .await;
    let database = Database::new(through);
    for (run, saved) in [(1, 0), (2, 2)] {
        let order = PlaceOrder::new(run, Trouble::None, 0);
        let result = database.execute(&order).await;
        assert_eq!(result, Err(CommandError::UnknownResult));
        // It must not be tried again, because it may be saved.
        assert_eq!(order.attempts.load(Ordering::Relaxed), 1);
        assert_eq!(rows(&db).await, (saved, saved));
    }
    let order = PlaceOrder::new(3, Trouble::None, 0);
    assert_eq!(database.execute(&order).await, Ok(3));
}

#[sqlx::test]
async fn a_thousand_failures_at_random_points_save_nothing_by_half(db: PgPool) {
    prepare(&db).await;
    // Every 10th COMMIT loses its connection, half of them after PostgreSQL saw it.
    let through = proxy(&db.connect_options(), |commit| {
        (commit % 10 == 9).then_some(commit % 20 == 19)
    })
    .await;
    let database = Database::new(through);
    let mut runs = JoinSet::new();
    let mut results = Vec::new();
    let mut random: u64 = 1;
    for run in 0..1000 {
        // A linear congruential generator: the same runs every time.
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let choice = random >> 33;
        let trouble = [Trouble::None, Trouble::Error, Trouble::Sql, Trouble::Kill];
        let mut order =
            PlaceOrder::new(run, trouble[(choice % 4) as usize], (choice / 4 % 6) as u32);
        // Half of the troubles are gone at the second attempt.
        order.bad_attempts = if (choice / 24).is_multiple_of(2) {
            1
        } else {
            u32::MAX
        };
        let database = database.clone();
        runs.spawn(async move { (run, database.execute(&order).await) });
        if runs.len() == 8 {
            results.push(runs.join_next().await.unwrap().unwrap());
        }
    }
    results.extend(runs.join_all().await);

    let mut counts = std::collections::BTreeMap::<_, u32>::new();
    for (run, result) in results {
        let rows: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM stock.taken WHERE run = $1),
                    (SELECT count(*) FROM orders.line WHERE run = $1),
                    (SELECT count(*) FROM kernel.change WHERE record_id = $1)",
        )
        .bind(run)
        .fetch_one(&db)
        .await
        .unwrap();
        let kind = result.as_ref().map_or_else(CommandError::kind, |_| "saved");
        *counts.entry(kind).or_default() += 1;
        match kind {
            "saved" => assert_eq!(rows, (2, 2, 3), "run {run}"),
            "unknown_result" => {
                assert!(rows == (0, 0, 0) || rows == (2, 2, 3), "run {run} {rows:?}");
            }
            _ => assert_eq!(rows, (0, 0, 0), "run {run} {result:?}"),
        }
    }
    // Every kind of ending really happened.
    for kind in [
        "saved",
        "unknown_result",
        "conflict",
        "internal",
        "temporary",
    ] {
        assert!(counts.get(kind).is_some_and(|&n| n >= 20), "{counts:?}");
    }
}

/// Adds one to `edits`, if the note still has the version that the caller read.
struct EditNote {
    id: i64,
    version: Version,
    text: String,
}

impl Command for EditNote {
    const NAME: &'static str = "orders.edit_note";
    type Output = Version;

    async fn run(&self, tx: &mut Tx) -> Result<Version, CommandError> {
        let current: Option<Version> =
            sqlx::query_scalar("SELECT version FROM orders.note WHERE id = $1 FOR UPDATE")
                .bind(self.id)
                .fetch_optional(tx.db())
                .await?;
        let next = self
            .version
            .check(current.ok_or(CommandError::NotFound("note"))?)?;
        sqlx::query(
            "UPDATE orders.note SET text = $1, version = $2, edits = edits + 1 WHERE id = $3",
        )
        .bind(&self.text)
        .bind(next)
        .bind(self.id)
        .execute(tx.db())
        .await?;
        tx.record("orders.note", self.id, "edited");
        Ok(next)
    }
}

#[sqlx::test]
async fn only_one_of_two_simultaneous_edits_succeeds(db: PgPool) {
    let database = prepare(&db).await;
    sqlx::raw_sql("INSERT INTO orders.note SELECT generate_series(1, 1000)")
        .execute(&db)
        .await
        .unwrap();
    for id in 1..=1000 {
        let edit = |text: &str| EditNote {
            id,
            version: Version::new(1),
            text: text.to_owned(),
        };
        let (a, b) = (edit("a"), edit("b"));
        let (a, b) = tokio::join!(database.execute(&a), database.execute(&b));
        let (good, bad) = if a.is_ok() { (a, b) } else { (b, a) };
        assert_eq!(good, Ok(Version::new(2)), "note {id}");
        let changed = CommandError::Conflict("the record has changed");
        assert_eq!(bad, Err(changed), "note {id}");
    }
    let once = "SELECT count(*) FROM orders.note WHERE edits = 1 AND version = 2";
    assert_eq!(number(&db, once).await, 1000);

    let missing = EditNote {
        id: 5000,
        version: Version::new(1),
        text: String::new(),
    };
    let result = database.execute(&missing).await;
    assert_eq!(result, Err(CommandError::NotFound("note")));
}

#[sqlx::test]
async fn a_deadlock_is_tried_again_from_fresh_data(db: PgPool) {
    /// Locks two notes, and meets the other command between them in the first attempt.
    struct Both {
        ids: [i64; 2],
        meet: Arc<Barrier>,
        attempts: AtomicU32,
    }
    impl Command for Both {
        const NAME: &'static str = "orders.both";
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            let first = self.attempts.fetch_add(1, Ordering::Relaxed) == 0;
            for id in self.ids {
                let edits: i64 =
                    sqlx::query_scalar("SELECT edits FROM orders.note WHERE id = $1 FOR UPDATE")
                        .bind(id)
                        .fetch_one(tx.db())
                        .await?;
                sqlx::query("UPDATE orders.note SET edits = $1 WHERE id = $2")
                    .bind(edits + 1)
                    .bind(id)
                    .execute(tx.db())
                    .await?;
                tx.record("orders.note", id, "edited");
                if first && id == self.ids[0] {
                    self.meet.wait().await;
                }
            }
            Ok(())
        }
    }
    let database = prepare(&db).await;
    sqlx::raw_sql("INSERT INTO orders.note VALUES (1), (2)")
        .execute(&db)
        .await
        .unwrap();
    let meet = Arc::new(Barrier::new(2));
    let both = |ids| Both {
        ids,
        meet: Arc::clone(&meet),
        attempts: AtomicU32::new(0),
    };
    let (a, b) = (both([1, 2]), both([2, 1]));
    let results = tokio::join!(database.execute(&a), database.execute(&b));
    assert_eq!(results, (Ok(()), Ok(())));
    let attempts = a.attempts.into_inner() + b.attempts.into_inner();
    assert_eq!(attempts, 3, "one of them must run twice");
    let sum = "SELECT sum(edits)::bigint FROM orders.note";
    assert_eq!(number(&db, sum).await, 4);
    // The entries of the stopped attempt are not in the log.
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 4);
}

/// Changes note 1, and then takes much longer than its limit.
struct Slow {
    in_database: bool,
}

impl Command for Slow {
    const NAME: &'static str = "orders.slow";
    const LIMIT: Duration = Duration::from_millis(300);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::raw_sql("UPDATE orders.note SET edits = 100 WHERE id = 1")
            .execute(tx.db())
            .await?;
        tx.record("orders.note", 1, "edited");
        if self.in_database {
            sqlx::raw_sql("SELECT pg_sleep(8)").execute(tx.db()).await?;
        } else {
            tokio::time::sleep(Duration::from_secs(8)).await;
        }
        Ok(())
    }
}

#[sqlx::test]
async fn a_slow_command_stops_and_frees_its_locks(db: PgPool) {
    let database = prepare(&db).await;
    sqlx::raw_sql("INSERT INTO orders.note VALUES (1)")
        .execute(&db)
        .await
        .unwrap();
    for in_database in [true, false] {
        let start = Instant::now();
        let result = database.execute(&Slow { in_database }).await;
        let too_long = CommandError::Temporary(Temporary::TimeLimit);
        assert_eq!(result, Err(too_long));
        sqlx::raw_sql("UPDATE orders.note SET edits = edits + 1 WHERE id = 1")
            .execute(&db)
            .await
            .unwrap();
        assert!(start.elapsed() < Duration::from_secs(4), "{in_database}");
    }
    assert_eq!(number(&db, "SELECT edits FROM orders.note").await, 2);
}

#[sqlx::test]
async fn nothing_is_saved_when_the_caller_leaves(db: PgPool) {
    let database = prepare(&db).await;
    sqlx::raw_sql("INSERT INTO orders.note VALUES (1)")
        .execute(&db)
        .await
        .unwrap();
    let slow = Slow { in_database: true };
    let left = tokio::time::timeout(Duration::from_millis(100), database.execute(&slow)).await;
    assert!(left.is_err());
    // Waits for the lock, so the slow command is over after this.
    sqlx::raw_sql("UPDATE orders.note SET edits = edits + 1")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(number(&db, "SELECT edits FROM orders.note").await, 1);
}

#[sqlx::test]
async fn data_can_be_read_but_not_changed_without_a_command(db: PgPool) {
    let database = prepare(&db).await;
    let insert = "INSERT INTO stock.taken VALUES (1)";
    let error = sqlx::raw_sql(insert).execute(database.read()).await;
    let error = error.unwrap_err();
    let code = error.as_database_error().unwrap().code().unwrap();
    assert_eq!(code, "25006");
    let count = "SELECT count(*) FROM stock.taken";
    assert_eq!(number(database.read(), count).await, 0);
}
