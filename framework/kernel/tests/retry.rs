//! Requests with a retry key on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{
    Answer, Command, CommandError, Database, KEEP_REQUESTS, Problems, RetryKey, Temporary, Tx,
};
use ecomminux_kernel::{Registry, Status, set_up};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPool;
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use support::proxy;

static TEST: Caller = Caller::system("test");

async fn prepare(db: &PgPool) -> Database {
    let registry = Registry::new(vec![]).unwrap();
    let status = Status::new(&registry);
    set_up(&registry, &db.connect_options(), &status)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE placed (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, cart bigint)",
    )
    .execute(db)
    .await
    .unwrap();
    Database::new((*db.connect_options()).clone(), &registry)
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const PLACED: &str = "SELECT count(*) FROM placed";

fn key(text: &str) -> RetryKey {
    RetryKey::new(text).unwrap()
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Trouble {
    #[default]
    None,
    Error,
    Sql,
    Kill,
}

/// Places an order, and returns its ID.
#[derive(Default, Serialize)]
struct PlaceOrder {
    cart: i64,
    #[serde(skip)]
    trouble: Trouble,
    /// How many attempts have the trouble.
    #[serde(skip)]
    bad_attempts: u32,
    #[serde(skip)]
    attempts: AtomicU32,
    /// Tells the test that the order is placed, and then waits for the test.
    #[serde(skip)]
    meet: Option<[Arc<Notify>; 2]>,
}

fn order(cart: i64) -> PlaceOrder {
    PlaceOrder {
        cart,
        ..PlaceOrder::default()
    }
}

impl Command for PlaceOrder {
    const NAME: &'static str = "order.place";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        problems.check(self.cart >= 0, "cart", "too_small", "Enter 0 or more");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let attempt = self.attempts.fetch_add(1, Ordering::Relaxed);
        let id = sqlx::query_scalar("INSERT INTO placed (cart) VALUES ($1) RETURNING id")
            .bind(self.cart)
            .fetch_one(tx.db())
            .await?;
        tx.record("order.order", id, "placed");
        if let Some([made, go]) = &self.meet {
            made.notify_one();
            go.notified().await;
        }
        if attempt < self.bad_attempts {
            let sql = match self.trouble {
                Trouble::None => return Ok(id),
                Trouble::Error => return Err(CommandError::Conflict("on purpose")),
                Trouble::Sql => "SELECT 1 / 0",
                Trouble::Kill => "SELECT pg_terminate_backend(pg_backend_pid())",
            };
            sqlx::raw_sql(sql).execute(tx.db()).await?;
        }
        Ok(id)
    }
}

fn first<T>(output: T) -> Result<Answer<T>, CommandError> {
    let repeated = false;
    Ok(Answer { output, repeated })
}

fn repeat<T>(output: T) -> Result<Answer<T>, CommandError> {
    let repeated = true;
    Ok(Answer { output, repeated })
}

#[sqlx::test]
async fn a_repeat_gets_the_first_answer_and_changes_nothing(db: PgPool) {
    let database = prepare(&db).await;
    assert_eq!(
        database.execute_once(&TEST, &key("a"), &order(7)).await,
        first(1)
    );
    for _ in 0..3 {
        assert_eq!(
            database.execute_once(&TEST, &key("a"), &order(7)).await,
            repeat(1)
        );
    }
    assert_eq!(number(&db, PLACED).await, 1);
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 1);
    // Without a key, or with another one, it is a new order.
    assert_eq!(database.execute(&TEST, &order(7)).await, Ok(2));
    assert_eq!(
        database.execute_once(&TEST, &key("b"), &order(7)).await,
        first(3)
    );
}

#[sqlx::test]
async fn a_failed_request_does_not_use_up_its_key(db: PgPool) {
    let database = prepare(&db).await;
    let invalid = database.execute_once(&TEST, &key("a"), &order(-1)).await;
    assert_eq!(invalid.unwrap_err().kind(), "invalid_input");
    for (trouble, kind) in [
        (Trouble::Error, "conflict"),
        (Trouble::Sql, "internal"),
        (Trouble::Kill, "temporary"),
    ] {
        let bad = PlaceOrder {
            trouble,
            bad_attempts: u32::MAX,
            ..order(7)
        };
        let error = database
            .execute_once(&TEST, &key("a"), &bad)
            .await
            .unwrap_err();
        assert_eq!(error.kind(), kind);
        assert_eq!(number(&db, "SELECT count(*) FROM kernel.request").await, 0);
    }
    let answer = database
        .execute_once(&TEST, &key("a"), &order(7))
        .await
        .unwrap();
    assert!(!answer.repeated);
    assert_eq!(number(&db, PLACED).await, 1);
}

#[sqlx::test]
async fn a_lost_connection_while_saving_gives_a_clear_answer(db: PgPool) {
    prepare(&db).await;
    // The first COMMIT does not reach PostgreSQL. The answer to the third is lost.
    let through = proxy(&db.connect_options(), |commit| match commit {
        0 => Some(false),
        2 => Some(true),
        _ => None,
    })
    .await;
    let database = Database::new(through, &Registry::new(vec![]).unwrap());
    let lost = order(1);
    let answer = database
        .execute_once(&TEST, &key("a"), &lost)
        .await
        .unwrap();
    assert!(!answer.repeated, "the first attempt was not saved");
    assert_eq!(lost.attempts.load(Ordering::Relaxed), 2);
    let saved = order(2);
    let answer = database
        .execute_once(&TEST, &key("b"), &saved)
        .await
        .unwrap();
    assert!(answer.repeated, "the first attempt was saved");
    assert_eq!(saved.attempts.load(Ordering::Relaxed), 1);
    assert_eq!(number(&db, PLACED).await, 2);
}

#[sqlx::test]
async fn an_unknown_result_is_never_reported_as_not_saved(db: PgPool) {
    prepare(&db).await;
    // The order is saved, and its answer is lost.
    let through = proxy(&db.connect_options(), |_| Some(true)).await;
    let database = Database::new(through, &Registry::new(vec![]).unwrap());
    // The second attempt fails before it knows whether the key exists.
    sqlx::raw_sql(
        "CREATE FUNCTION once_only() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
             IF (SELECT count(*) FROM placed) > 0 THEN
                 RAISE EXCEPTION USING ERRCODE = '57P03';
             END IF;
             RETURN NULL;
         END $$;
         CREATE TRIGGER t BEFORE INSERT ON kernel.request
             FOR EACH STATEMENT EXECUTE FUNCTION once_only();",
    )
    .execute(&db)
    .await
    .unwrap();
    let result = database.execute_once(&TEST, &key("a"), &order(1)).await;
    assert_eq!(result, Err(CommandError::UnknownResult));
    assert_eq!(number(&db, PLACED).await, 1);
    // Without a lost answer, the same trouble is a normal temporary error.
    let result = database.execute_once(&TEST, &key("b"), &order(1)).await;
    let unavailable = CommandError::Temporary(Temporary::Unavailable);
    assert_eq!(result, Err(unavailable));
}

#[sqlx::test]
async fn a_thousand_requests_with_failures_have_one_effect_each(db: PgPool) {
    prepare(&db).await;
    // Every 10th COMMIT loses its connection, half of them after PostgreSQL saw it.
    let through = proxy(&db.connect_options(), |commit| {
        (commit % 10 == 9).then_some(commit % 20 == 19)
    })
    .await;
    let database = Database::new(through, &Registry::new(vec![]).unwrap());
    let send = |cart: i64, choice: u64, database: Database| async move {
        let key = key(&format!("request {cart}"));
        let mut failures = Vec::new();
        let troubles = [Trouble::None, Trouble::Error, Trouble::Sql, Trouble::Kill];
        // The caller sends the same request until it gets an answer. The trouble ends some time.
        for send in 0.. {
            assert!(send < 20, "{failures:?}");
            let mut order = order(cart);
            if send < choice / 4 % 3 {
                order.trouble = troubles[(choice % 4) as usize];
                order.bad_attempts = u32::MAX;
            }
            let work = database.execute_once(&TEST, &key, &order);
            // Sometimes the caller leaves before it gets the answer.
            let patience = if send == 0 && (choice / 12).is_multiple_of(4) {
                Duration::from_micros(choice / 48 % 6000)
            } else {
                Duration::from_secs(60)
            };
            match timeout(patience, work).await {
                Ok(Ok(answer)) => return (cart, answer, failures),
                Ok(Err(error)) => failures.push(error.kind()),
                Err(_) => failures.push("left"),
            }
        }
        unreachable!()
    };
    let mut requests = JoinSet::new();
    let mut results = Vec::new();
    let mut random: u64 = 1;
    for cart in 0..1000 {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        requests.spawn(send(cart, random >> 33, database.clone()));
        if requests.len() == 8 {
            results.push(requests.join_next().await.unwrap().unwrap());
        }
    }
    results.extend(requests.join_all().await);

    let mut counts = BTreeMap::<_, u32>::new();
    for (cart, answer, failures) in results {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM placed WHERE cart = $1")
            .bind(cart)
            .fetch_all(&db)
            .await
            .unwrap();
        assert_eq!(ids, [answer.output], "cart {cart} {failures:?}");
        let ending = if answer.repeated { "repeated" } else { "saved" };
        for word in failures.into_iter().chain([ending]) {
            *counts.entry(word).or_default() += 1;
        }
    }
    let same = "SELECT count(*) FROM kernel.request r JOIN placed p ON r.answer::text = p.id::text";
    assert_eq!(number(&db, same).await, 1000);
    // Every kind of ending really happened.
    for word in [
        "saved",
        "repeated",
        "conflict",
        "internal",
        "temporary",
        "left",
    ] {
        assert!(counts.get(word).is_some_and(|&n| n >= 20), "{counts:?}");
    }
}

#[sqlx::test]
async fn copies_sent_together_have_one_effect_and_one_answer(db: PgPool) {
    let database = prepare(&db).await;
    for cart in 0..1000 {
        let mut copies = JoinSet::new();
        for _ in 0..5 {
            let database = database.clone();
            let key = key(&format!("cart {cart}"));
            copies.spawn(async move {
                database
                    .execute_once(&TEST, &key, &order(cart))
                    .await
                    .unwrap()
            });
        }
        let answers = copies.join_all().await;
        let firsts = answers.iter().filter(|answer| !answer.repeated).count();
        assert_eq!(firsts, 1, "cart {cart}");
        assert!(answers.iter().all(|a| a.output == answers[0].output));
    }
    assert_eq!(number(&db, PLACED).await, 1000);
    let carts = "SELECT count(DISTINCT cart) FROM placed";
    assert_eq!(number(&db, carts).await, 1000);
}

#[sqlx::test]
async fn a_copy_waits_for_the_first_one_and_other_keys_do_not(db: PgPool) {
    let database = prepare(&db).await;
    for fails in [true, false] {
        let name = format!("key {fails}");
        let [made, go] = [Arc::new(Notify::new()), Arc::new(Notify::new())];
        let running = PlaceOrder {
            trouble: Trouble::Error,
            bad_attempts: u32::from(fails),
            meet: Some([Arc::clone(&made), Arc::clone(&go)]),
            ..order(7)
        };
        let start = |order: PlaceOrder| {
            let (database, key) = (database.clone(), key(&name));
            tokio::spawn(async move { database.execute_once(&TEST, &key, &order).await })
        };
        let running = start(running);
        made.notified().await;
        let copy = start(order(7));
        let other = key(&format!("other {fails}"));
        let quick = order(8);
        timeout(
            Duration::from_secs(3),
            database.execute_once(&TEST, &other, &quick),
        )
        .await
        .expect("another key must not wait")
        .unwrap();
        let waiting = "SELECT count(*) FROM pg_stat_activity
            WHERE datname = current_database() AND wait_event_type = 'Lock'";
        while number(&db, waiting).await == 0 {
            sleep(Duration::from_millis(5)).await;
        }
        assert!(!copy.is_finished());
        go.notify_one();
        let (running, copy) = (running.await.unwrap(), copy.await.unwrap().unwrap());
        assert_eq!(running.is_err(), fails);
        assert_eq!(
            copy.repeated, !fails,
            "after a failure, the copy does the work"
        );
    }
    let of_7 = "SELECT count(*) FROM placed WHERE cart = 7";
    assert_eq!(number(&db, of_7).await, 2);
}

/// Has a short limit, so that a waiting copy gives up soon.
#[derive(Serialize)]
struct Impatient;

impl Command for Impatient {
    const NAME: &'static str = "order.impatient";
    const ACCESS: Access = Access::Public;
    const LIMIT: Duration = Duration::from_millis(400);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

#[sqlx::test]
async fn a_copy_does_not_wait_longer_than_the_time_limit(db: PgPool) {
    let database = prepare(&db).await;
    let mut open = db.begin().await.unwrap();
    sqlx::raw_sql("INSERT INTO kernel.request VALUES ('system test', 'a', 'x')")
        .execute(&mut *open)
        .await
        .unwrap();
    let start = Instant::now();
    let result = database.execute_once(&TEST, &key("a"), &Impatient).await;
    let too_long = CommandError::Temporary(Temporary::TimeLimit);
    assert_eq!(result, Err(too_long));
    assert!(start.elapsed() < Duration::from_secs(2));
    open.rollback().await.unwrap();
    assert_eq!(
        database.execute_once(&TEST, &key("a"), &Impatient).await,
        first(())
    );
}

#[sqlx::test]
async fn a_key_works_for_one_request_of_one_caller(db: PgPool) {
    /// The same input as `PlaceOrder`, for another command.
    #[derive(Serialize)]
    struct CancelOrder {
        cart: i64,
    }
    impl Command for CancelOrder {
        const NAME: &'static str = "order.cancel";
        const ACCESS: Access = Access::Public;
        type Output = i64;
        async fn run(&self, _: &mut Tx) -> Result<i64, CommandError> {
            panic!("must not run for cart {}", self.cart)
        }
    }
    let database = prepare(&db).await;
    let answer = database.execute_once(&TEST, &key("a"), &order(7)).await;
    assert_eq!(answer, first(1));
    let reused = database.execute_once(&TEST, &key("a"), &order(8)).await;
    assert_eq!(reused, Err(CommandError::KeyReused));
    let reused = database
        .execute_once(&TEST, &key("a"), &CancelOrder { cart: 7 })
        .await;
    assert_eq!(reused, Err(CommandError::KeyReused));
    assert_eq!(number(&db, PLACED).await, 1);
    // The key still works for its own request, and another caller can choose the same one.
    assert_eq!(
        database.execute_once(&TEST, &key("a"), &order(7)).await,
        repeat(1)
    );
    let visitor = |id: &str| Caller::visitor(id);
    for (id, answer) in [("1", first(2)), ("2", first(3)), ("1", repeat(2))] {
        let result = database
            .execute_once(&visitor(id), &key("a"), &order(7))
            .await;
        assert_eq!(result, answer, "visitor {id}");
    }
    // Visitors without an ID would share their keys.
    let nobody = database
        .execute_once(&visitor(""), &key("a"), &order(7))
        .await;
    assert_eq!(nobody.unwrap_err().kind(), "internal");

    for bad in [String::new(), "x".repeat(256), "a\0b".to_owned()] {
        let error = RetryKey::new(bad).unwrap_err();
        assert_eq!(error.kind(), "invalid_input");
    }
    assert!(RetryKey::new("é".repeat(255)).is_ok());
}

#[sqlx::test]
async fn the_input_is_not_saved_and_the_answer_can_be_anything(db: PgPool) {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Welcome {
        text: Option<String>,
        numbers: Vec<i64>,
    }
    #[derive(Serialize)]
    struct Register {
        email: &'static str,
        /// Its order differs each time.
        extra: HashMap<String, String>,
    }
    impl Command for Register {
        const NAME: &'static str = "customer.register";
        const ACCESS: Access = Access::Public;
        type Output = Welcome;
        async fn run(&self, tx: &mut Tx) -> Result<Welcome, CommandError> {
            tx.nothing_to_record();
            Ok(Welcome {
                text: Some("\"é\"\n".into()),
                numbers: vec![i64::MAX, i64::MIN],
            })
        }
    }
    let register = || Register {
        email: "anna@example.com",
        extra: (0..20).map(|n| (n.to_string(), "Hanoi".into())).collect(),
    };
    let database = prepare(&db).await;
    let answer = database
        .execute_once(&TEST, &key("a"), &register())
        .await
        .unwrap();
    for _ in 0..20 {
        let again = database.execute_once(&TEST, &key("a"), &register()).await;
        assert_eq!(again, repeat(answer.output.clone()));
    }
    let leaks = "SELECT count(*) FROM kernel.request r
        WHERE r::text ~ 'anna|Hanoi' OR convert_from(fingerprint, 'LATIN1') ~ 'anna|Hanoi'";
    assert_eq!(number(&db, leaks).await, 0);

    // As if an older program had saved another kind of answer.
    sqlx::raw_sql("UPDATE kernel.request SET answer = '{\"old\": 1}'")
        .execute(&db)
        .await
        .unwrap();
    let result = database.execute_once(&TEST, &key("a"), &register()).await;
    assert_eq!(result, Err(CommandError::AlreadyDone));
}

#[sqlx::test]
async fn old_keys_are_removed_and_newer_ones_still_work(db: PgPool) {
    let database = prepare(&db).await;
    for name in ["old", "new"] {
        let answer = database.execute_once(&TEST, &key(name), &order(1)).await;
        assert!(!answer.unwrap().repeated);
    }
    sqlx::raw_sql(
        "UPDATE kernel.request SET saved_at = saved_at - interval '25 h' WHERE key = 'old';
         INSERT INTO kernel.request SELECT 'many', n, 'x', '1', '2020-01-01'
         FROM generate_series(1, 10001) n",
    )
    .execute(&db)
    .await
    .unwrap();
    let removed = database.remove_old_requests(KEEP_REQUESTS).await;
    assert_eq!(removed, Ok(10_002));
    let new = database.execute_once(&TEST, &key("new"), &order(1)).await;
    assert_eq!(new, repeat(2));
    // After the keeping time, the same request counts as new.
    let old = database.execute_once(&TEST, &key("old"), &order(1)).await;
    assert!(!old.unwrap().repeated);
}
