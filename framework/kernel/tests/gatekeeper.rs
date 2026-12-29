//! What happens without an answer about a caller. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ecomminux_kernel::access::{
    Access, Answering, Caller, Decision, Gatekeeper, KeyKind, KeyOwner, Permission, Question,
};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx};
use ecomminux_kernel::{Module, Registry, RegistryError, Status, set_up};
use serde::Serialize;
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

const EDIT: Permission = Permission::new("shop.edit", "Edit");

#[derive(Clone, Copy)]
enum How {
    /// Knows everybody, and allows what this says.
    Says(bool),
    /// Does not know the caller, but says yes.
    Stranger,
    Fails,
    /// PostgreSQL works on the question for too long.
    SlowQuery,
    /// Its own code never ends.
    Silent,
    /// A statement fails, but it ignores that and says yes.
    HidesError,
}

#[derive(Clone)]
struct Sample {
    name: &'static str,
    how: How,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Sample {
    fn new(how: How) -> Self {
        let name = "sample";
        let asked = Arc::default();
        Self { name, how, asked }
    }
}

const YES: Decision = Decision {
    known: true,
    allowed: true,
    staff: Some(7),
};

impl Gatekeeper for Sample {
    fn ask<'a>(
        &'a self,
        db: &'a mut PgConnection,
        question: Question<'a>,
    ) -> Answering<'a, Decision> {
        let Question {
            caller,
            key,
            permission,
            sign_in: _,
        } = question;
        let line = format!("{caller} {key:?} {permission:?}");
        self.asked.lock().unwrap().push(line);
        Box::pin(async move {
            match self.how {
                How::Says(allowed) => return Ok(Decision { allowed, ..YES }),
                How::Stranger => {
                    return Ok(Decision {
                        known: false,
                        ..YES
                    });
                }
                How::Fails => return Err(CommandError::internal("on purpose")),
                How::SlowQuery => {
                    sqlx::query("SELECT pg_sleep(60)").execute(db).await?;
                }
                How::Silent => std::future::pending().await,
                How::HidesError => {
                    let _ = sqlx::query("SELECT 1 / 0").execute(db).await;
                }
            }
            Ok(YES)
        })
    }

    /// Any text is a key of caller 5.
    fn owner_of<'a>(&'a self, _: &'a PgPool, key: &'a str) -> Answering<'a, Option<KeyOwner>> {
        self.asked.lock().unwrap().push(format!("key {key}"));
        Box::pin(async {
            Ok(Some(KeyOwner {
                caller: 5,
                key: 6,
                kind: KeyKind::Agent,
            }))
        })
    }

    fn staff_behind<'a>(&'a self, _: &'a PgPool, _: i64) -> Answering<'a, Option<i64>> {
        Box::pin(async { Ok(None) })
    }

    fn names<'a>(&'a self, _: &'a PgPool, _: &'a [i64]) -> Answering<'a, HashMap<i64, String>> {
        Box::pin(async { Ok(HashMap::from([(5, "Writer".to_owned())])) })
    }
}

impl Module for Sample {
    fn name(&self) -> &'static str {
        self.name
    }
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> {
        Some(Arc::new(self.clone()))
    }
}

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
}

#[derive(Serialize)]
struct Edit;
struct Browse;

async fn write(tx: &mut Tx) -> Result<(), CommandError> {
    tx.nothing_to_record();
    let done = sqlx::query("INSERT INTO public.done VALUES (1)");
    done.execute(tx.db()).await?;
    Ok(())
}

impl Command for Edit {
    const NAME: &'static str = "shop.edit";
    const ACCESS: Access = Access::Needs(&EDIT);
    const LIMIT: Duration = Duration::from_secs(1);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        write(tx).await
    }
}

impl Command for Browse {
    const NAME: &'static str = "shop.browse";
    const ACCESS: Access = Access::Public;
    const LIMIT: Duration = Duration::from_secs(1);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        write(tx).await
    }
}

async fn start(db: &PgPool, sample: Option<&Sample>) -> Database {
    let mut modules: Vec<Box<dyn Module>> = vec![Box::new(Shop)];
    if let Some(sample) = sample {
        modules.push(Box::new(sample.clone()));
    }
    let registry = Registry::new(modules).unwrap();
    let options = (*db.connect_options()).clone();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let create = "CREATE TABLE IF NOT EXISTS public.done (n int)";
    sqlx::raw_sql(create).execute(db).await.unwrap();
    Database::new(options, &registry)
}

async fn done(db: &PgPool) -> i64 {
    let count = sqlx::query_scalar("SELECT count(*) FROM public.done");
    count.fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn without_a_gatekeeper_only_shoppers_and_the_system_get_in(db: PgPool) {
    let database = start(&db, None).await;
    let unknown = Err(CommandError::UnknownCaller);
    let staff = Caller::staff(1);
    assert_eq!(database.execute(&staff, &Edit).await, unknown);
    assert_eq!(database.execute(&staff, &Browse).await, unknown);
    assert_eq!(database.check(&staff, &EDIT).await, unknown);
    let key = database.caller_of("ecomminux_00").await;
    assert_eq!(key.unwrap_err(), CommandError::UnknownCaller);
    assert!(database.caller_names(&[1]).await.unwrap().is_empty());
    assert_eq!(done(&db).await, 0);

    let visitor = Caller::visitor("a");
    assert_eq!(database.execute(&visitor, &Browse).await, Ok(()));
    let refused = Err(CommandError::NotAllowed("shop.edit".to_owned()));
    assert_eq!(database.execute(&visitor, &Edit).await, refused);
    let system = Caller::system("test");
    assert_eq!(database.execute(&system, &Edit).await, Ok(()));
    assert_eq!(done(&db).await, 2);
}

#[sqlx::test]
async fn it_is_asked_about_staff_apps_and_agents_only(db: PgPool) {
    let sample = Sample::new(How::Says(true));
    let database = start(&db, Some(&sample)).await;
    for caller in [Caller::visitor("a"), Caller::system("test")] {
        let _ = database.execute(&caller, &Edit).await;
        database.execute(&caller, &Browse).await.unwrap();
        let _ = database.check(&caller, &EDIT).await;
    }
    // This start belongs to sessions of customers.
    let session = database.caller_of("ecomminux_customer_00").await;
    assert_eq!(session.unwrap_err(), CommandError::UnknownCaller);
    assert!(sample.asked.lock().unwrap().is_empty());

    let agent = database.caller_of("abc").await.unwrap();
    assert_eq!(agent.to_string(), "agent 5");
    database.execute(&agent, &Edit).await.unwrap();
    database.execute(&agent, &Browse).await.unwrap();
    let staff = Caller::staff(7);
    database.check(&staff, &EDIT).await.unwrap();
    // A repeat is asked about too.
    let key = RetryKey::new("a").unwrap();
    for _ in 0..2 {
        database.execute_once(&staff, &key, &Edit).await.unwrap();
    }
    let asked = std::mem::take(&mut *sample.asked.lock().unwrap());
    let staff = "7 None Some(\"shop.edit\")";
    let expected = [
        "key abc",
        "5 Some(6) None",
        "5 Some(6) Some(\"shop.edit\")",
        "5 Some(6) None",
        staff,
        staff,
        staff,
    ];
    assert_eq!(asked, expected);
    let names = database.caller_names(&[5]).await.unwrap();
    assert_eq!(names[&5], "Writer");
}

#[sqlx::test]
async fn an_answer_that_is_missing_never_means_yes(db: PgPool) {
    for (how, expected) in [
        (How::Says(false), "not_allowed"),
        (How::Stranger, "unknown_caller"),
        (How::Fails, "internal"),
        (How::SlowQuery, "temporary"),
        (How::Silent, "temporary"),
        (How::HidesError, "internal"),
    ] {
        let database = start(&db, Some(&Sample::new(how))).await;
        let staff = Caller::staff(7);
        let begin = Instant::now();
        let error = database.execute(&staff, &Edit).await.unwrap_err();
        assert_eq!(error.kind(), expected);
        assert!(begin.elapsed() < Duration::from_secs(10));
        if !matches!(how, How::HidesError) {
            let read = database.check(&staff, &EDIT).await.unwrap_err();
            assert_eq!(read.kind(), expected);
            assert!(begin.elapsed() < Duration::from_secs(10));
        }
        if !matches!(how, How::Says(_)) {
            // It must be known, also for what everybody may do.
            database.execute(&staff, &Browse).await.unwrap_err();
        }
        // Shoppers do not notice.
        let visitor = Caller::visitor("a");
        database.execute(&visitor, &Browse).await.unwrap();
    }
    // Only the visitors.
    assert_eq!(done(&db).await, 6);
}

#[test]
fn two_gatekeepers_stop_the_start() {
    let one = |name| -> Box<dyn Module> {
        let sample = Sample::new(How::Says(true));
        Box::new(Sample { name, ..sample })
    };
    let error = Registry::new(vec![one("one"), one("two")]).err().unwrap();
    let (first, second) = ("one", "two");
    assert_eq!(error, RegistryError::TwoGatekeepers { first, second });
    assert!(error.to_string().contains("\"one\" and module \"two\""));
}
