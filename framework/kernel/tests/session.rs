//! Sessions of customers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "support/gate.rs"]
mod gate;
#[path = "support/notes.rs"]
mod notes;

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, MAINTAIN, Session};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::{Registry, Status, set_up};
use notes::Notes;
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

struct Start(i64);
struct End;
struct EndAll(i64);
struct Look;
struct Manage;

impl Command for Start {
    const NAME: &'static str = "test.start";
    const ACCESS: Access = Access::Public;
    type Output = Session;
    async fn run(&self, tx: &mut Tx) -> Result<Session, CommandError> {
        tx.nothing_to_record();
        tx.start_session(self.0, DAY).await
    }
}

impl Command for End {
    const NAME: &'static str = "test.end";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        tx.end_session().await
    }
}

impl Command for EndAll {
    const NAME: &'static str = "test.end_all";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        tx.end_sessions(self.0).await
    }
}

impl Command for Look {
    const NAME: &'static str = "test.look";
    const ACCESS: Access = Access::Public;
    type Output = Option<i64>;
    async fn run(&self, tx: &mut Tx) -> Result<Option<i64>, CommandError> {
        tx.nothing_to_record();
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

async fn database(db: &PgPool) -> Database {
    database_with(db, Notes::default()).await
}

async fn database_with(db: &PgPool, notes: Notes) -> Database {
    let registry = Registry::new(vec![Box::new(notes), Box::new(gate::Gate)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    gate::create(db).await;
    Database::new((*db.connect_options()).clone(), &registry)
}

async fn sign_in(database: &Database, customer: i64) -> (Caller, String) {
    let session = database.execute(&TEST, &Start(customer)).await.unwrap();
    let text = session.reveal().to_owned();
    assert!(!format!("{session:?}").contains(&text));
    (database.caller_of(&text).await.unwrap(), text)
}

#[sqlx::test]
async fn a_session_is_a_customer_without_permissions(db: PgPool) {
    let notes = Notes::default();
    let database = database_with(&db, notes.clone()).await;
    // A staff member with the same number is somebody else.
    let staff = gate::staff(&db, &["kernel.maintain"]).await;
    database
        .execute(&Caller::staff(staff), &Manage)
        .await
        .unwrap();
    let (anna, _) = sign_in(&database, 1).await;
    notes.take();
    assert_eq!(anna.to_string(), "customer 1");
    assert_eq!((anna.id(), anna.customer_id()), (None, Some(1)));
    assert_eq!(Caller::staff(1).customer_id(), None);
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
async fn an_ended_session_is_refused_at_once(db: PgPool) {
    let database = database(&db).await;
    let (phone, phone_text) = sign_in(&database, 1).await;
    let (laptop, _) = sign_in(&database, 1).await;
    let (ben, _) = sign_in(&database, 2).await;
    // Nobody else ends a session with it.
    database.execute(&TEST, &End).await.unwrap();
    database.execute(&phone, &End).await.unwrap();
    let unknown = Err(CommandError::UnknownCaller);
    // Also for somebody who was recognised before.
    assert_eq!(database.execute(&phone, &Look).await, unknown);
    let again = database.caller_of(&phone_text).await;
    assert_eq!(again.unwrap_err(), CommandError::UnknownCaller);
    assert_eq!(database.execute(&laptop, &Look).await, Ok(Some(1)));
    database.execute(&TEST, &EndAll(1)).await.unwrap();
    assert_eq!(database.execute(&laptop, &Look).await, unknown);
    assert_eq!(database.execute(&ben, &Look).await, Ok(Some(2)));
}

#[sqlx::test]
async fn an_expired_session_is_refused_and_deleted(db: PgPool) {
    let database = database(&db).await;
    let (anna, text) = sign_in(&database, 1).await;
    let expire = "UPDATE kernel.session SET expires_at = now() - interval '1 second'";
    sqlx::raw_sql(expire).execute(&db).await.unwrap();
    let look = database.execute(&anna, &Look).await;
    assert_eq!(look, Err(CommandError::UnknownCaller));
    let again = database.caller_of(&text).await;
    assert_eq!(again.unwrap_err(), CommandError::UnknownCaller);
    sign_in(&database, 2).await;
    let left: Vec<i64> = sqlx::query_scalar("SELECT customer_id FROM kernel.session")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(left, [2]);
}

#[sqlx::test]
async fn a_wrong_text_is_nobody(db: PgPool) {
    let database = database(&db).await;
    let (_, text) = sign_in(&database, 1).await;
    let wrong = [
        "ecomminux_customer_".to_owned(),
        text.replace("customer_", ""),
        format!("{text}0"),
        text.to_uppercase(),
    ];
    for text in wrong {
        let answer = database.caller_of(&text).await;
        assert_eq!(answer.unwrap_err(), CommandError::UnknownCaller);
    }
}
