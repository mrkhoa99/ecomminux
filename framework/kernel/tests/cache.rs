//! The tagged cache on a real PostgreSQL, see `DATABASE_URL`. Each `Copy` is like a copy of the program.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::cache::{Answer, Cache};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::{Registry, Status, set_up};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tokio::sync::Notify;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep};

const TEST: Caller = Caller::system("test");
const MEGABYTE: usize = 1_000_000;

/// After this time, no copy may give an old answer.
const SECOND: Duration = Duration::from_secs(1);

struct Copy {
    database: Database,
    cache: Cache,
    following: JoinHandle<()>,
    made: Arc<AtomicUsize>,
}

impl Copy {
    async fn start(db: &PgPool) -> Self {
        Self::with(db, 10 * MEGABYTE).await
    }

    async fn with(db: &PgPool, bytes: usize) -> Self {
        let registry = Registry::new(Vec::new()).unwrap();
        let cache = Cache::new(bytes);
        let database = Database::new((*db.connect_options()).clone(), &registry);
        let database = database.with_cache(cache.clone());
        let mut copy = Self {
            database,
            cache,
            following: tokio::spawn(async {}),
            made: Arc::default(),
        };
        copy.follow().await;
        copy
    }

    async fn follow(&mut self) {
        let (cache, database) = (self.cache.clone(), self.database.clone());
        self.following = tokio::spawn(async move { cache.follow(&database).await });
        self.until_it_works().await;
    }

    async fn until_it_works(&self) {
        let begin = Instant::now();
        while !self.cache.status().works {
            assert!(begin.elapsed() < Duration::from_secs(10));
            sleep(Duration::from_millis(5)).await;
        }
    }

    /// The number of this record, which is also its only tag.
    async fn number(&self, id: i64) -> i64 {
        let name = format!("number:{id}");
        let body = self.database.cached(&name, || async {
            self.made.fetch_add(1, Ordering::SeqCst);
            load(&self.database, id).await
        });
        String::from_utf8(body.await.unwrap().to_vec())
            .unwrap()
            .parse()
            .unwrap()
    }

    fn made(&self) -> usize {
        self.made.load(Ordering::SeqCst)
    }

    async fn set(&self, id: i64, number: i64) {
        let set = Set {
            id,
            number,
            fails: false,
        };
        self.database.execute(&TEST, &set).await.unwrap();
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.following.abort();
    }
}

async fn load(database: &Database, id: i64) -> Result<Answer, CommandError> {
    let sql = "SELECT number::text FROM thing WHERE id = $1";
    let number: String = sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(database.read())
        .await?;
    Ok(Answer {
        good_for: None,
        body: number.into_bytes(),
        tags: vec![format!("thing:{id}")],
    })
}

struct Set {
    id: i64,
    number: i64,
    fails: bool,
}

impl Command for Set {
    const NAME: &'static str = "test.set";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("UPDATE thing SET number = $2 WHERE id = $1")
            .bind(self.id)
            .bind(self.number)
            .execute(tx.db())
            .await?;
        tx.clear(format!("thing:{}", self.id));
        tx.nothing_to_record();
        match self.fails {
            true => Err(CommandError::Conflict("as the test wants")),
            false => Ok(()),
        }
    }
}

/// Clears these tags.
struct Clear(Vec<String>);

impl Command for Clear {
    const NAME: &'static str = "test.clear";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for tag in &self.0 {
            tx.clear(tag.clone());
        }
        tx.nothing_to_record();
        Ok(())
    }
}

async fn things(db: &PgPool) {
    let registry = Registry::new(Vec::new()).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    sql(
        db,
        "CREATE TABLE public.thing (id bigint PRIMARY KEY, number bigint NOT NULL)",
    )
    .await;
    sql(
        db,
        "INSERT INTO thing SELECT id, 0 FROM generate_series(1, 200) id",
    )
    .await;
}

async fn sql(db: &PgPool, sql: &str) {
    let sql = AssertSqlSafe(sql.to_owned());
    sqlx::raw_sql(sql).execute(db).await.unwrap();
}

// The clear rules. They were written before the code.

#[sqlx::test]
async fn an_answer_is_kept_until_its_tag_is_cleared(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    for _ in 0..3 {
        assert_eq!([copy.number(1).await, copy.number(2).await], [0, 0]);
    }
    assert_eq!(copy.made(), 2);
    copy.set(1, 5).await;
    sleep(SECOND).await;
    for _ in 0..3 {
        assert_eq!([copy.number(1).await, copy.number(2).await], [5, 0]);
    }
    assert_eq!(copy.made(), 3);
}

#[sqlx::test]
async fn a_failed_command_clears_nothing(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    let set = Set {
        id: 1,
        number: 5,
        fails: true,
    };
    copy.database.execute(&TEST, &set).await.unwrap_err();
    sleep(SECOND).await;
    assert_eq!(copy.number(1).await, 0);
    assert_eq!(copy.made(), 1);
}

#[sqlx::test]
async fn an_answer_can_have_many_tags(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    let made = AtomicUsize::new(0);
    let get = |name: &'static str, tags: &[&str]| {
        let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
        let answer = Answer {
            good_for: None,
            body: name.into(),
            tags,
        };
        copy.database.cached(name, || async {
            made.fetch_add(1, Ordering::SeqCst);
            Ok(answer)
        })
    };
    for (clear, expected) in [("nothing", 0), ("a", 2), ("b", 1), ("c", 1), ("d", 0)] {
        get("1", &["a", "b"]).await.unwrap();
        get("2", &["a", "c"]).await.unwrap();
        get("3", &[]).await.unwrap();
        made.store(0, Ordering::SeqCst);
        let clear = Clear(vec![clear.to_owned()]);
        copy.database.execute(&TEST, &clear).await.unwrap();
        sleep(SECOND).await;
        get("1", &["a", "b"]).await.unwrap();
        get("2", &["a", "c"]).await.unwrap();
        get("3", &[]).await.unwrap();
        assert_eq!(
            made.load(Ordering::SeqCst),
            expected,
            "{clear:?}",
            clear = clear.0
        );
    }
}

#[sqlx::test]
async fn every_copy_hears_of_a_clear(db: PgPool) {
    things(&db).await;
    let copies = [
        Copy::start(&db).await,
        Copy::start(&db).await,
        Copy::start(&db).await,
    ];
    for number in 1..4 {
        for copy in &copies {
            assert_eq!(copy.number(1).await, number - 1);
        }
        let writer = usize::try_from(number).unwrap() % copies.len();
        copies[writer].set(1, number).await;
        sleep(SECOND).await;
        for copy in &copies {
            assert_eq!(copy.number(1).await, number);
        }
    }
}

#[sqlx::test]
async fn an_answer_from_old_data_is_not_kept(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    let (loaded, go_on) = (Notify::new(), Notify::new());
    let old = copy.database.cached("number:1", || async {
        let answer = load(&copy.database, 1).await;
        loaded.notify_one();
        go_on.notified().await;
        answer
    });
    let change = async {
        loaded.notified().await;
        copy.set(1, 5).await;
        // The copy has heard of the clear long before the answer is there.
        sleep(SECOND).await;
        go_on.notify_one();
    };
    let (old, ()) = tokio::join!(old, change);
    assert_eq!(&*old.unwrap(), b"0");
    assert_eq!(copy.number(1).await, 5);
}

#[sqlx::test]
async fn commands_can_be_saved_in_another_order(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    copy.number(2).await;
    // It has the lower number, and is saved last.
    let mut first = db.begin().await.unwrap();
    let late = "UPDATE thing SET number = 7 WHERE id = 1;
        INSERT INTO kernel.cache_clear (tags) VALUES ('{thing:1}')";
    sqlx::raw_sql(late).execute(&mut *first).await.unwrap();
    copy.set(2, 8).await;
    sleep(SECOND).await;
    assert_eq!([copy.number(1).await, copy.number(2).await], [0, 8]);
    first.commit().await.unwrap();
    sleep(SECOND).await;
    assert_eq!([copy.number(1).await, copy.number(2).await], [7, 8]);
}

#[sqlx::test]
async fn without_the_database_nothing_kept_is_given(db: PgPool) {
    things(&db).await;
    let mut copy = Copy::start(&db).await;
    assert_eq!(copy.number(1).await, 0);
    copy.following.abort();
    let other = Copy::start(&db).await;
    other.set(1, 5).await;
    sleep(SECOND).await;
    assert!(!copy.cache.status().works);
    let made = copy.made();
    assert_eq!([copy.number(1).await, copy.number(1).await], [5, 5]);
    assert_eq!(copy.made(), made + 2);
    copy.follow().await;
    assert_eq!(copy.number(1).await, 5);
}

// The rest

#[sqlx::test]
async fn many_requests_make_an_answer_once(db: PgPool) {
    things(&db).await;
    let copy = Arc::new(Copy::start(&db).await);
    let made = Arc::new(AtomicUsize::new(0));
    let ask = |answer: Result<usize, CommandError>| {
        let (copy, made) = (Arc::clone(&copy), Arc::clone(&made));
        async move {
            let body = copy.database.cached("slow", || async {
                made.fetch_add(1, Ordering::SeqCst);
                sleep(Duration::from_millis(100)).await;
                answer.map(|length| Answer {
                    good_for: None,
                    body: vec![7; length],
                    tags: vec!["slow".to_owned()],
                })
            });
            body.await.map(|body| body.len())
        }
    };
    // Everybody tries it after a failure. One that is too large to keep is still shared.
    let failure = CommandError::Conflict("as the test wants");
    for (answer, expected) in [(Err(failure), 100), (Ok(2 * MEGABYTE), 1), (Ok(3), 1)] {
        made.store(0, Ordering::SeqCst);
        let begin = Instant::now();
        let requests: JoinSet<_> = (0..100).map(|_| ask(answer.clone())).collect();
        for result in requests.join_all().await {
            assert_eq!(result, answer);
        }
        assert_eq!(made.load(Ordering::SeqCst), expected);
        assert!(begin.elapsed() < SECOND, "{:?}", begin.elapsed());
    }
}

#[sqlx::test]
async fn the_next_one_goes_on_if_somebody_leaves(db: PgPool) {
    things(&db).await;
    let copy = Arc::new(Copy::start(&db).await);
    let begun = Arc::new(Notify::new());
    let first = tokio::spawn({
        let (copy, begun) = (Arc::clone(&copy), Arc::clone(&begun));
        async move {
            let never = copy.database.cached("number:1", || async {
                begun.notify_one();
                std::future::pending().await
            });
            never.await.map(|_| ())
        }
    });
    begun.notified().await;
    let others: JoinSet<_> = (0..10)
        .map(|_| {
            let copy = Arc::clone(&copy);
            async move { copy.number(1).await }
        })
        .collect();
    sleep(Duration::from_millis(50)).await;
    assert_eq!(copy.made(), 0);
    first.abort();
    assert_eq!(others.join_all().await, [0; 10]);
    assert_eq!(copy.made(), 1);
}

#[sqlx::test]
async fn the_oldest_answers_make_room(db: PgPool) {
    things(&db).await;
    let copy = Copy::with(&db, MEGABYTE).await;
    let made = AtomicUsize::new(0);
    let get = async |n: usize| {
        let name = n.to_string();
        let body = copy.database.cached(&name, || async {
            made.fetch_add(1, Ordering::SeqCst);
            Ok(Answer {
                good_for: None,
                body: vec![7; 90_000],
                tags: vec!["all".to_owned()],
            })
        });
        body.await.unwrap();
    };
    for n in 0..10 {
        get(n).await;
    }
    // Now 1 is the one that nobody has asked for the longest time.
    get(0).await;
    assert_eq!(made.load(Ordering::SeqCst), 10);
    for n in 10..14 {
        get(n).await;
        get(0).await;
    }
    assert_eq!(made.load(Ordering::SeqCst), 14);
    get(1).await;
    assert_eq!(made.load(Ordering::SeqCst), 15);
    let status = copy.cache.status();
    assert!((9..=11).contains(&status.answers), "{status:?}");
    assert_eq!((status.found, status.made), (5, 15));
    let clear = Clear(vec!["all".to_owned()]);
    copy.database.execute(&TEST, &clear).await.unwrap();
    sleep(SECOND).await;
    assert_eq!(copy.cache.status().answers, 0);
}

#[sqlx::test]
async fn it_can_be_switched_off(db: PgPool) {
    things(&db).await;
    let registry = Registry::new(Vec::new()).unwrap();
    let options = (*db.connect_options()).clone();
    let none = Database::new(options, &registry);
    for database in [none.clone(), none.with_cache(Cache::new(0))] {
        for number in 1..4 {
            let sql = "UPDATE thing SET number = $1 WHERE id = 1";
            sqlx::query(sql).bind(number).execute(&db).await.unwrap();
            let body = database.cached("number:1", || load(&database, 1)).await;
            assert_eq!(*body.unwrap(), *number.to_string().as_bytes());
        }
    }
}

#[sqlx::test]
async fn very_many_clears_remove_everything(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    copy.number(2).await;
    sql(
        &db,
        "INSERT INTO kernel.cache_clear (tags)
        SELECT ARRAY['other:' || n] FROM generate_series(1, 5000) n",
    )
    .await;
    copy.set(1, 5).await;
    sleep(SECOND).await;
    assert_eq!([copy.number(1).await, copy.number(2).await], [5, 0]);
    assert_eq!(copy.made(), 4);
    // The next clears are again only for their own tags.
    copy.set(1, 6).await;
    sleep(SECOND).await;
    assert_eq!([copy.number(1).await, copy.number(2).await], [6, 0]);
    assert_eq!(copy.made(), 5);
}

#[sqlx::test]
async fn old_clears_are_removed(db: PgPool) {
    things(&db).await;
    let mut asleep = Copy::start(&db).await;
    asleep.number(1).await;
    asleep.number(2).await;
    asleep.following.abort();
    let mut copy = Copy::start(&db).await;
    copy.number(1).await;
    copy.set(1, 5).await;
    let clears = async || {
        let count = "SELECT count(*) FROM kernel.cache_clear";
        sqlx::query_scalar::<_, i64>(count)
            .fetch_one(&db)
            .await
            .unwrap()
    };
    // A copy looks for old clears when it starts. Each time here, it is 11 minutes later.
    for left in [1, 0] {
        sql(
            &db,
            "UPDATE kernel.cache_removal SET at = at - interval '11 minutes'",
        )
        .await;
        copy.following.abort();
        copy.follow().await;
        sleep(SECOND).await;
        assert_eq!(clears().await, left);
    }
    assert_eq!(copy.number(1).await, 5);
    assert_eq!(copy.number(2).await, 0);
    // It cannot know what it has missed.
    asleep.follow().await;
    assert_eq!([asleep.number(1).await, asleep.number(2).await], [5, 0]);
    assert_eq!(asleep.made(), 4);
}

#[sqlx::test]
async fn one_failure_does_not_stop_the_cache(db: PgPool) {
    things(&db).await;
    let copy = Arc::new(Copy::start(&db).await);
    let made = Arc::new(AtomicUsize::new(0));
    let mut requests = JoinSet::new();
    // At every moment, somebody is waiting or making it. Only the first ones fail.
    for n in 0..100 {
        let (copy, made) = (Arc::clone(&copy), Arc::clone(&made));
        requests.spawn(async move {
            sleep(Duration::from_millis(10 * n)).await;
            let body = copy.database.cached("busy", || async {
                made.fetch_add(1, Ordering::SeqCst);
                sleep(Duration::from_millis(100)).await;
                if n < 10 {
                    return Err(CommandError::Conflict("as the test wants"));
                }
                Ok(Answer {
                    good_for: None,
                    body: vec![7],
                    tags: Vec::new(),
                })
            });
            let _ = body.await;
        });
    }
    requests.join_all().await;
    let made = made.load(Ordering::SeqCst);
    assert!(made <= 30, "{made}");
}

#[sqlx::test]
async fn constant_clears_do_not_make_a_queue(db: PgPool) {
    things(&db).await;
    let copy = Arc::new(Copy::start(&db).await);
    let clearing = tokio::spawn({
        let copy = Arc::clone(&copy);
        async move {
            loop {
                let clear = Clear(vec!["busy".to_owned()]);
                copy.database.execute(&TEST, &clear).await.unwrap();
                sleep(Duration::from_millis(20)).await;
            }
        }
    });
    // The second one takes too long to be shared.
    for (takes, most) in [(400, 1000), (1200, 3000)] {
        let begin = Instant::now();
        let mut requests = JoinSet::new();
        for _ in 0..20 {
            let copy = Arc::clone(&copy);
            requests.spawn(async move {
                let body = copy.database.cached("busy", || async {
                    sleep(Duration::from_millis(takes)).await;
                    Ok(Answer {
                        good_for: None,
                        body: vec![7],
                        tags: vec!["busy".to_owned()],
                    })
                });
                body.await.unwrap();
            });
        }
        requests.join_all().await;
        let took = begin.elapsed();
        assert!(took < Duration::from_millis(most), "{took:?}");
    }
    clearing.abort();
}

/// Those who wait get what the first one has made, but not if it is too old by then.
#[sqlx::test]
async fn an_old_answer_is_not_shared(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    let ask = || {
        copy.database.cached("number:1", || async {
            let answer = load(&copy.database, 1).await;
            sleep(SECOND + Duration::from_millis(300)).await;
            answer
        })
    };
    let second = async {
        sleep(Duration::from_millis(50)).await;
        ask().await
    };
    let change = async {
        sleep(Duration::from_millis(100)).await;
        copy.set(1, 5).await;
    };
    let (first, second, ()) = tokio::join!(ask(), second, change);
    assert_eq!(&*first.unwrap(), b"0");
    assert_eq!(&*second.unwrap(), b"5");
}

#[sqlx::test]
async fn a_tag_is_saved_once_for_each_command(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    let tags = ["b", "a", "b"].map(str::to_owned).to_vec();
    copy.database.execute(&TEST, &Clear(tags)).await.unwrap();
    copy.database.execute(&TEST, &Clear(vec![])).await.unwrap();
    let sql = "SELECT tags FROM kernel.cache_clear";
    let saved: Vec<Vec<String>> = sqlx::query_scalar(sql).fetch_all(&db).await.unwrap();
    assert_eq!(saved, [["a", "b"]]);
}

#[sqlx::test]
async fn a_database_that_does_not_answer_stops_the_cache(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    let mut lock = db.begin().await.unwrap();
    let wait = "LOCK TABLE kernel.cache_clear IN ACCESS EXCLUSIVE MODE";
    sqlx::raw_sql(wait).execute(&mut *lock).await.unwrap();
    sleep(SECOND + Duration::from_millis(300)).await;
    assert!(!copy.cache.status().works);
    assert_eq!([copy.number(1).await, copy.number(1).await], [0, 0]);
    assert_eq!(copy.made(), 3);
    lock.rollback().await.unwrap();
    copy.until_it_works().await;
    copy.set(1, 5).await;
    sleep(SECOND).await;
    assert_eq!(copy.number(1).await, 5);
}

/// Transaction numbers mean nothing on another server, so nothing from before can be trusted.
#[sqlx::test]
async fn a_new_connection_begins_with_nothing(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    copy.number(2).await;
    // As after a restore: the change is there, and nobody hears of it.
    sql(&db, "UPDATE thing SET number = 5 WHERE id = 1").await;
    cut_connections(&db).await;
    sleep(SECOND).await;
    copy.until_it_works().await;
    assert_eq!([copy.number(1).await, copy.number(2).await], [5, 0]);
}

#[sqlx::test]
async fn a_copy_that_may_have_missed_a_removal_forgets_everything(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    for (removals, made) in [(1, 1), (2, 2), (1, 2)] {
        copy.number(1).await;
        let removal = format!("UPDATE kernel.cache_removal SET number = number + {removals}");
        sql(&db, &removal).await;
        sleep(SECOND).await;
        copy.number(1).await;
        assert_eq!(copy.made(), made);
    }
}

#[sqlx::test]
async fn a_command_can_clear_very_many_tags(db: PgPool) {
    things(&db).await;
    let copy = Copy::start(&db).await;
    copy.number(1).await;
    copy.number(2).await;
    let tags = (0..20_000).map(|n| format!("other:{n}")).collect();
    copy.database.execute(&TEST, &Clear(tags)).await.unwrap();
    sleep(SECOND).await;
    assert_eq!(copy.cache.status().answers, 0);
    copy.number(1).await;
    copy.number(1).await;
    assert_eq!(copy.made(), 3);
}

/// Only the connections that read the clears.
async fn cut_connections(db: &PgPool) -> i64 {
    let cut = "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
        WHERE datname = current_database() AND application_name = 'ecomminux cache'";
    sqlx::query_scalar(cut).fetch_one(db).await.unwrap()
}

/// SC-001: three copies, constant edits, and connections that are cut.
#[sqlx::test]
async fn no_answer_is_older_than_a_second(db: PgPool) {
    const THINGS: usize = 20;
    things(&db).await;
    // For each thing, when each of its numbers was saved, from 0.
    let saved: Arc<[std::sync::Mutex<Vec<Instant>>]> =
        (0..THINGS).map(|_| vec![Instant::now()].into()).collect();
    let stop = Arc::new(AtomicBool::new(false));
    let is_running = {
        let stop = Arc::clone(&stop);
        move || !stop.load(Ordering::SeqCst)
    };
    let mut work = JoinSet::new();
    let mut copies = Vec::new();
    for _ in 0..3 {
        copies.push(Arc::new(Copy::start(&db).await));
    }
    for (place, copy) in copies.iter().enumerate() {
        let (copy, saved, runs) = (Arc::clone(copy), Arc::clone(&saved), is_running.clone());
        // Each copy changes its own things.
        work.spawn(async move {
            let mut turn = place;
            while runs() {
                let thing = turn;
                let number = saved[thing].lock().unwrap().len();
                copy.set(
                    i64::try_from(thing).unwrap() + 1,
                    i64::try_from(number).unwrap(),
                )
                .await;
                saved[thing].lock().unwrap().push(Instant::now());
                turn += 3;
                if turn >= THINGS {
                    turn = place;
                }
                sleep(Duration::from_millis(7)).await;
            }
            0
        });
    }
    for (place, copy) in copies.iter().cycle().take(12).enumerate() {
        let (copy, saved, runs) = (Arc::clone(copy), Arc::clone(&saved), is_running.clone());
        work.spawn(async move {
            let (mut answers, mut thing) = (0, place);
            while runs() {
                thing = (thing + 7) % THINGS;
                let begin = Instant::now();
                let number = copy.number(i64::try_from(thing).unwrap() + 1).await;
                let number = usize::try_from(number).unwrap();
                // Was the next number saved more than a second before the question?
                let next = saved[thing].lock().unwrap().get(number + 1).copied();
                if let Some(next) = next {
                    let age = begin.saturating_duration_since(next);
                    assert!(age <= SECOND, "{age:?}");
                }
                answers += 1;
                tokio::task::yield_now().await;
            }
            answers
        });
    }
    let begin = Instant::now();
    let mut cuts = 0;
    while begin.elapsed() < Duration::from_secs(12) {
        sleep(Duration::from_millis(1500)).await;
        cuts += cut_connections(&db).await;
    }
    stop.store(true, Ordering::SeqCst);
    let answers: usize = work.join_all().await.into_iter().sum();
    let made: usize = copies.iter().map(|copy| copy.made()).sum();
    println!("{answers} answers, {made} made, {cuts} connections cut");
    assert!(answers > 10_000 && made < answers / 2 && cuts > 10);
}
