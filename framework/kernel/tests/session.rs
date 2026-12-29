//! Customers who are signed in, and what happens without an answer about them. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "support/gate.rs"]
mod gate;
#[path = "support/notes.rs"]
mod notes;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ecomminux_kernel::access::{
    Access, Answering, Caller, MAINTAIN, SESSION_START, SessionOwner, Sessions,
};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx};
use ecomminux_kernel::{Module, Registry, RegistryError, Status, set_up};
use notes::Notes;
use serde::Serialize;
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

#[derive(Clone, Copy, Default)]
enum How {
    /// Every session is one of customer 1.
    #[default]
    Works,
    Ended,
    Fails,
    /// PostgreSQL works on the question for too long.
    SlowQuery,
    /// Its own code never ends.
    Silent,
    /// A statement fails, but it ignores that and says yes.
    HidesError,
}

#[derive(Clone, Default)]
struct Door {
    how: Arc<Mutex<How>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Door {
    fn does(&self, how: How) {
        *self.how.lock().unwrap() = how;
    }
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
    fn note(&self, line: String) -> How {
        self.asked.lock().unwrap().push(line);
        *self.how.lock().unwrap()
    }
}

impl Module for Door {
    fn name(&self) -> &'static str {
        "door"
    }
    fn sessions(&self) -> Option<Arc<dyn Sessions>> {
        Some(Arc::new(self.clone()))
    }
}

async fn answer(how: How, db: &mut PgConnection) -> Result<bool, CommandError> {
    match how {
        How::Works => {}
        How::Ended => return Ok(false),
        How::Fails => return Err(CommandError::internal("on purpose")),
        How::SlowQuery => {
            sqlx::query("SELECT pg_sleep(60)").execute(db).await?;
        }
        How::Silent => std::future::pending().await,
        How::HidesError => {
            let _ = sqlx::query("SELECT 1 / 0").execute(db).await;
        }
    }
    Ok(true)
}

impl Sessions for Door {
    fn owner_of<'a>(
        &'a self,
        db: &'a PgPool,
        text: &'a str,
    ) -> Answering<'a, Option<SessionOwner>> {
        let how = self.note(format!("text {text}"));
        let (customer, session) = (1, 9);
        Box::pin(async move {
            let known = answer(how, &mut *db.acquire().await?).await?;
            Ok(known.then_some(SessionOwner { customer, session }))
        })
    }

    fn is_open<'a>(&'a self, db: &'a mut PgConnection, owner: SessionOwner) -> Answering<'a, bool> {
        let how = self.note(format!("{} {}", owner.customer, owner.session));
        Box::pin(answer(how, db))
    }
}

/// Saves something, and gives the customer.
#[derive(Serialize)]
struct Look;
struct Manage;

impl Command for Look {
    const NAME: &'static str = "test.look";
    const ACCESS: Access = Access::Public;
    const LIMIT: Duration = Duration::from_secs(1);
    type Output = Option<i64>;
    async fn run(&self, tx: &mut Tx) -> Result<Option<i64>, CommandError> {
        tx.nothing_to_record();
        let done = sqlx::query("INSERT INTO public.done VALUES (1)");
        done.execute(tx.db()).await?;
        Ok(tx.caller().customer_id())
    }
}

impl Command for Manage {
    const NAME: &'static str = "test.manage";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

async fn start(db: &PgPool, door: Option<&Door>, notes: Notes) -> Database {
    let mut modules: Vec<Box<dyn Module>> = vec![Box::new(notes), Box::new(gate::Gate)];
    if let Some(door) = door {
        modules.push(Box::new(door.clone()));
    }
    let registry = Registry::new(modules).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    gate::create(db).await;
    let create = "CREATE TABLE public.done (n int)";
    sqlx::raw_sql(create).execute(db).await.unwrap();
    Database::new((*db.connect_options()).clone(), &registry)
}

async fn done(db: &PgPool) -> i64 {
    let count = sqlx::query_scalar("SELECT count(*) FROM public.done");
    count.fetch_one(db).await.unwrap()
}

fn text() -> String {
    format!("{SESSION_START}abc")
}

#[sqlx::test]
async fn a_customer_never_has_a_permission(db: PgPool) {
    let notes = Notes::default();
    let database = start(&db, Some(&Door::default()), notes.clone()).await;
    // A staff member with the same number is somebody else.
    let staff = gate::staff(&db, &["kernel.maintain"]).await;
    assert_eq!(staff, 1);
    let staff = Caller::staff(staff);
    database.execute(&staff, &Manage).await.unwrap();
    notes.take();
    let anna = database.caller_of(&text()).await.unwrap();
    assert_eq!(anna.to_string(), "customer 1");
    assert_eq!((anna.id(), anna.customer_id()), (None, Some(1)));
    assert_eq!(anna.session_id(), Some(9));
    assert_eq!((staff.customer_id(), staff.session_id()), (None, None));
    assert_eq!(database.execute(&anna, &Look).await, Ok(Some(1)));
    let refused = CommandError::NotAllowed("kernel.maintain".to_owned());
    let manage = database.execute(&anna, &Manage).await;
    assert_eq!(manage, Err(refused.clone()));
    let read = database.check(&anna, &MAINTAIN).await;
    assert_eq!(read, Err(refused));
    // Nothing of it looks like something of the staff member.
    let lines = [
        "test.look by customer 1: saved",
        "test.manage by customer 1: not_allowed",
    ];
    assert_eq!(notes.take(), lines);
}

#[sqlx::test]
async fn it_is_asked_about_customers_only_and_each_time(db: PgPool) {
    let door = Door::default();
    let database = start(&db, Some(&door), Notes::default()).await;
    let staff = Caller::staff(gate::staff(&db, &[]).await);
    let (_, key) = gate::app(&db, &[]).await;
    let app = database.caller_of(&key).await.unwrap();
    for caller in [staff, app, Caller::visitor("a"), Caller::system("test")] {
        database.execute(&caller, &Look).await.unwrap();
        let _ = database.check(&caller, &MAINTAIN).await;
    }
    // An access key is a secret, so it must not get to this module.
    for wrong in [
        "",
        "ecomminux_00",
        "ecomminux_customer",
        " ecomminux_customer_a",
    ] {
        let error = database.caller_of(wrong).await.unwrap_err();
        assert_eq!(error, CommandError::UnknownCaller);
    }
    assert_eq!(door.asked(), [""; 0]);

    let anna = database.caller_of(&text()).await.unwrap();
    let key = RetryKey::new("a").unwrap();
    for _ in 0..2 {
        database.execute_once(&anna, &key, &Look).await.unwrap();
    }
    let _ = database.check(&anna, &MAINTAIN).await;
    let first = format!("text {}", text());
    assert_eq!(door.asked(), [&*first, "1 9", "1 9", "1 9"]);

    // The saved answer of a repeat is only for somebody who is still signed in.
    door.does(How::Ended);
    let repeat = database.execute_once(&anna, &key, &Look).await;
    assert_eq!(repeat.unwrap_err(), CommandError::UnknownCaller);
}

#[sqlx::test]
async fn an_answer_that_is_missing_never_means_yes(db: PgPool) {
    let door = Door::default();
    let database = start(&db, Some(&door), Notes::default()).await;
    let anna = database.caller_of(&text()).await.unwrap();
    for (how, expected) in [
        (How::Ended, "unknown_caller"),
        (How::Fails, "internal"),
        (How::SlowQuery, "temporary"),
        (How::Silent, "temporary"),
        (How::HidesError, "internal"),
    ] {
        door.does(how);
        let begin = Instant::now();
        let error = database.execute(&anna, &Look).await.unwrap_err();
        assert_eq!(error.kind(), expected);
        // The two reads wait at the same time, because each can take some seconds.
        let text = text();
        let (read, sign_in) =
            tokio::join!(database.check(&anna, &MAINTAIN), database.caller_of(&text));
        if !matches!(how, How::HidesError) {
            assert_eq!(read.unwrap_err().kind(), expected);
            assert_eq!(sign_in.unwrap_err().kind(), expected);
        }
        assert!(begin.elapsed() < Duration::from_secs(10));
        let visitor = Caller::visitor("a");
        assert_eq!(database.execute(&visitor, &Look).await, Ok(None));
    }
    // Only the visitors.
    assert_eq!(done(&db).await, 5);
}

#[sqlx::test]
async fn without_a_module_nobody_is_signed_in(db: PgPool) {
    let door = Door::default();
    let with = start(&db, Some(&door), Notes::default()).await;
    let anna = with.caller_of(&text()).await.unwrap();
    let registry = Registry::new(vec![Box::new(gate::Gate)]).unwrap();
    let without = Database::new((*db.connect_options()).clone(), &registry);
    let unknown = CommandError::UnknownCaller;
    assert_eq!(without.caller_of(&text()).await.unwrap_err(), unknown);
    assert_eq!(without.execute(&anna, &Look).await, Err(unknown.clone()));
    assert_eq!(without.check(&anna, &MAINTAIN).await, Err(unknown));
    let visitor = Caller::visitor("a");
    assert_eq!(without.execute(&visitor, &Look).await, Ok(None));
}

#[test]
fn two_modules_with_sessions_stop_the_start() {
    struct Other;
    impl Module for Other {
        fn name(&self) -> &'static str {
            "other"
        }
        fn sessions(&self) -> Option<Arc<dyn Sessions>> {
            Some(Arc::new(Door::default()))
        }
    }
    let modules: Vec<Box<dyn Module>> = vec![Box::new(Door::default()), Box::new(Other)];
    let (first, second) = ("door", "other");
    let error = Registry::new(modules).err().unwrap();
    assert_eq!(error, RegistryError::TwoSessions { first, second });
}
