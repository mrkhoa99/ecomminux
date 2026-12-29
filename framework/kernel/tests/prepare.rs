//! Requests that prepare something before their transaction, on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "support/notes.rs"]
mod notes;
mod support;

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, Permission};
use ecomminux_kernel::command::{
    Answer, Command, CommandError, Database, Prepare, Problems, RetryKey, Temporary, Tx,
};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use notes::Notes;
use serde::Serialize;
use sqlx::postgres::PgPool;
use support::proxy;
use tokio::sync::Notify;

static TEST: Caller = Caller::system("test");

const CLEAN: Permission = Permission::new("order.clean", "Clean up");

struct Orders;

impl Module for Orders {
    fn name(&self) -> &'static str {
        "order"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[CLEAN]
    }
}

fn registry() -> Registry {
    Registry::new(vec![Box::new(Orders)]).unwrap()
}

async fn start(db: &PgPool) -> Database {
    start_with(db, registry()).await
}

async fn start_with(db: &PgPool, registry: Registry) -> Database {
    let status = Status::new(&registry);
    let options = db.connect_options();
    set_up(&registry, &options, &status).await.unwrap();
    let sql = "CREATE TABLE placed (price bigint)";
    sqlx::raw_sql(sql).execute(db).await.unwrap();
    Database::new((*options).clone(), &registry)
}

fn key(text: &str) -> RetryKey {
    RetryKey::new(text).unwrap()
}

/// What the client sends. The price is looked up.
#[derive(Default, Serialize)]
struct Buy {
    cart: i64,
    /// How often this was prepared.
    #[serde(skip)]
    prepared: AtomicI64,
    #[serde(skip)]
    during: Mutex<Option<During>>,
}

/// What happens while it is prepared.
enum During {
    Fail,
    /// The same request comes a second time, is faster, and then this one fails.
    Overtaken([Arc<Notify>; 2]),
    Hang,
}

fn buy(cart: i64) -> Buy {
    Buy {
        cart,
        ..Buy::default()
    }
}

impl Buy {
    fn but(self, during: During) -> Self {
        *self.during.lock().unwrap() = Some(during);
        self
    }
    fn prepared(&self) -> i64 {
        self.prepared.load(Ordering::Relaxed)
    }
}

/// Lets the clock run again when the preparation is stopped.
struct Paused;

impl Drop for Paused {
    fn drop(&mut self) {
        tokio::time::resume();
    }
}

impl Prepare for Buy {
    type Command = SaveOrder;

    async fn prepare(&self, _: &Database, _: &Caller) -> Result<SaveOrder, CommandError> {
        let times = self.prepared.fetch_add(1, Ordering::Relaxed);
        let during = self.during.lock().unwrap().take();
        match during {
            None => {}
            Some(During::Fail) => return Err(CommandError::Conflict("the cart is empty")),
            Some(During::Overtaken([begun, go])) => {
                begun.notify_one();
                go.notified().await;
                return Err(CommandError::Conflict("the cart is empty"));
            }
            Some(During::Hang) => {
                tokio::time::pause();
                let _paused = Paused;
                std::future::pending::<()>().await;
            }
        }
        // Another price each time.
        Ok(SaveOrder { price: 10 + times })
    }
}

/// It has no `Serialize`, because only the input says whether two requests are the same.
struct SaveOrder {
    price: i64,
}

impl Command for SaveOrder {
    const NAME: &'static str = "order.save";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        problems.check(self.price < 13, "price", "too_large", "Too much");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO placed VALUES ($1)";
        sqlx::query(sql).bind(self.price).execute(tx.db()).await?;
        tx.record("order.order", self.price, "created");
        Ok(self.price)
    }
}

async fn prices(db: &PgPool) -> Vec<i64> {
    let sql = "SELECT price FROM placed ORDER BY price";
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

fn answer(output: i64, repeated: bool) -> Result<Answer<i64>, CommandError> {
    Ok(Answer { output, repeated })
}

#[sqlx::test]
async fn a_repeat_is_not_prepared(db: PgPool) {
    let database = start(&db).await;
    let request = buy(7);
    let send = async |name: &str| database.prepare_once(&TEST, &key(name), &request).await;
    assert_eq!(send("a").await, answer(10, false));
    *request.during.lock().unwrap() = Some(During::Fail);
    for _ in 0..3 {
        assert_eq!(send("a").await, answer(10, true));
    }
    assert_eq!(request.prepared(), 1);

    // Another input with the same key is a mistake, and needs no preparation either.
    let other = buy(8);
    let reused = database.prepare_once(&TEST, &key("a"), &other).await;
    assert_eq!(reused, Err(CommandError::KeyReused));
    assert_eq!(other.prepared(), 0);
    // The key of somebody else says nothing.
    let guest = Caller::visitor("ada");
    let own = database.prepare_once(&guest, &key("a"), &other).await;
    assert_eq!(own, answer(10, false));
    assert_eq!(prices(&db).await, [10, 10]);
}

#[sqlx::test]
async fn a_failure_does_not_use_up_the_key(db: PgPool) {
    let notes = Notes::default();
    let registry = Registry::new(vec![Box::new(Orders), Box::new(notes.clone())]).unwrap();
    let database = start_with(&db, registry).await;
    let request = buy(7).but(During::Fail);
    let send = async || database.prepare_once(&TEST, &key("a"), &request).await;
    let failed = Err(CommandError::Conflict("the cart is empty"));
    assert_eq!(send().await, failed);
    assert_eq!(send().await, answer(11, false));

    // The command still checks itself.
    let request = buy(7);
    request.prepared.store(3, Ordering::Relaxed);
    let wrong = database.prepare_once(&TEST, &key("b"), &request).await;
    assert!(matches!(wrong, Err(CommandError::Invalid(_))), "{wrong:?}");
    assert_eq!(prices(&db).await, [11]);
    // The recorder also hears of the failure of a preparation.
    let results = ["conflict", "saved", "invalid_input"];
    let lines = results.map(|result| format!("order.save by system test: {result}"));
    assert_eq!(notes.take(), lines);
}

/// Its cart is empty because the same request was faster. "The cart is empty" would be wrong.
#[sqlx::test]
async fn an_overtaken_request_gets_the_first_answer(db: PgPool) {
    let database = start(&db).await;
    let [begun, go] = [Arc::new(Notify::new()), Arc::new(Notify::new())];
    let during = During::Overtaken([Arc::clone(&begun), Arc::clone(&go)]);
    let request = buy(7).but(during);
    let same = buy(7);
    let key = key("a");
    let faster = async {
        begun.notified().await;
        let first = database.prepare_once(&TEST, &key, &same).await;
        assert_eq!(first, answer(10, false));
        go.notify_one();
    };
    let (slow, ()) = tokio::join!(database.prepare_once(&TEST, &key, &request), faster);
    assert_eq!(slow, answer(10, true));
    assert_eq!(prices(&db).await, [10]);
}

struct Clean(AtomicI64);

impl Serialize for Clean {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

struct Cleaned;

impl Prepare for Clean {
    type Command = Cleaned;
    async fn prepare(&self, _: &Database, _: &Caller) -> Result<Cleaned, CommandError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Cleaned)
    }
}

impl Command for Cleaned {
    const NAME: &'static str = "order.clean";
    const ACCESS: Access = Access::Needs(&CLEAN);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

#[sqlx::test]
async fn the_permission_comes_first(db: PgPool) {
    let database = start(&db).await;
    let request = Clean(AtomicI64::new(0));
    let guest = Caller::visitor("ada");
    let refused = database.prepare_once(&guest, &key("a"), &request).await;
    assert!(
        matches!(refused, Err(CommandError::NotAllowed(_))),
        "{refused:?}"
    );
    assert_eq!(request.0.load(Ordering::Relaxed), 0);
    let allowed = database.prepare_once(&TEST, &key("a"), &request).await;
    assert!(allowed.is_ok(), "{allowed:?}");
}

#[sqlx::test]
async fn a_lost_answer_is_found(db: PgPool) {
    start(&db).await;
    // The first commit arrives, but its answer does not.
    let options = proxy(&db.connect_options(), |commit| {
        (commit == 0).then_some(true)
    })
    .await;
    let database = Database::new(options, &registry());
    let request = buy(7);
    let found = database.prepare_once(&TEST, &key("a"), &request).await;
    assert_eq!(found, answer(10, true));
    assert_eq!(prices(&db).await, [10]);
}

/// The clean-up removes the old key between the look and the answer.
#[sqlx::test]
async fn a_key_that_goes_away_meanwhile(db: PgPool) {
    let database = start(&db).await;
    let request = buy(7);
    let send = async || database.prepare_once(&TEST, &key("a"), &request).await;
    assert_eq!(send().await, answer(10, false));
    let mut clean_up = db.begin().await.unwrap();
    let sql = "DELETE FROM kernel.request";
    sqlx::raw_sql(sql).execute(&mut *clean_up).await.unwrap();
    let remove = async {
        let sql = "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'";
        for _ in 0..500 {
            let waiting: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        clean_up.commit().await.unwrap();
    };
    let (again, ()) = tokio::join!(send(), remove);
    // It has not been prepared, so it cannot be done. The client asks again.
    assert_eq!(again, Err(CommandError::Temporary(Temporary::Busy)));
    assert_eq!(send().await, answer(11, false));
}

#[sqlx::test]
async fn a_preparation_has_a_limit(db: PgPool) {
    let database = start(&db).await;
    let request = buy(7).but(During::Hang);
    // The clock of the test jumps to the limit.
    let begin = tokio::time::Instant::now();
    let late = database.prepare_once(&TEST, &key("a"), &request).await;
    let seconds = begin.elapsed().as_secs();
    assert!((30..40).contains(&seconds), "{seconds}");
    assert_eq!(late, Err(CommandError::Temporary(Temporary::TimeLimit)));
}
