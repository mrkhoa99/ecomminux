//! A module of a project that keeps its own record. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "support/gate.rs"]
mod gate;
mod support;

use std::sync::{Arc, Mutex};

use ecomminux_kernel::access::{Access, Caller, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx};
use ecomminux_kernel::record::{Ended, Recorder, Recording};
use ecomminux_kernel::report::{Report, Reporter, Sending};
use ecomminux_kernel::{Module, Registry, RegistryError, Status, set_up};
use serde::Serialize;
use sqlx::PgConnection;
use sqlx::postgres::{PgConnectOptions, PgPool};

type Heard = Arc<Mutex<Vec<String>>>;

/// Writes each word that it hears into a table, and remembers failures.
struct Diary {
    name: &'static str,
    heard: Heard,
}

struct Pen(Heard);

/// The diary refuses this record.
const FULL: i64 = 15;

fn text(ended: &Ended<'_>) -> String {
    let changes = ended.changes.iter();
    let changes: Vec<_> = changes
        .map(|c| format!("{} {} {}", c.kind, c.record_id, c.action))
        .collect();
    let staff = ended.staff.map_or(String::new(), |id| format!(" for {id}"));
    let missing = ended
        .missing
        .map_or(String::new(), |name| format!(" needs {name}"));
    let (command, caller, result) = (ended.command, ended.caller, ended.result);
    format!("{command} by {caller}{staff}: {result}{missing} {changes:?}")
}

impl Recorder for Pen {
    fn saved<'a>(
        &'a self,
        db: &'a mut PgConnection,
        ended: Ended<'a>,
    ) -> Recording<'a, Option<i64>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(text(&ended));
            let id = sqlx::query_scalar("INSERT INTO public.diary (text) VALUES ($1) RETURNING id")
                .bind(text(&ended))
                .fetch_one(db)
                .await?;
            // PostgreSQL knows nothing of this failure.
            if ended.changes.iter().any(|change| change.record_id == FULL) {
                return Err(CommandError::Conflict("the diary is full"));
            }
            Ok(Some(id))
        })
    }

    fn failed<'a>(
        &'a self,
        _: &'a PgPool,
        ended: Ended<'a>,
        lost: Option<i64>,
    ) -> Recording<'a, ()> {
        let lost = lost.map_or(String::new(), |id| format!(" lost {id}"));
        self.0.lock().unwrap().push(text(&ended) + &lost);
        Box::pin(async { Ok(()) })
    }
}

impl Module for Diary {
    fn name(&self) -> &'static str {
        self.name
    }
    fn recorder(&self) -> Option<Arc<dyn Recorder>> {
        Some(Arc::new(Pen(Arc::clone(&self.heard))))
    }
}

#[derive(Serialize)]
struct Make(i64);

impl Command for Make {
    const NAME: &'static str = "test.make";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        sqlx::query("INSERT INTO public.made VALUES ($1)")
            .bind(self.0)
            .execute(tx.db())
            .await?;
        if self.0 < 0 {
            return Err(CommandError::NotFound("record"));
        }
        tx.record("test.record", self.0, "made");
        Ok(self.0)
    }
}

struct Secret;

impl Command for Secret {
    const NAME: &'static str = "test.secret";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

async fn prepare(db: &PgPool, options: PgConnectOptions) -> (Database, Heard) {
    let heard = Heard::default();
    let diary = Diary {
        name: "diary",
        heard: Arc::clone(&heard),
    };
    let registry = Registry::new(vec![Box::new(diary), Box::new(gate::Gate)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE public.made (id bigint);
         CREATE TABLE public.diary (id bigint GENERATED ALWAYS AS IDENTITY, text text NOT NULL)",
    )
    .execute(db)
    .await
    .unwrap();
    gate::create(db).await;
    (Database::new(options, &registry), heard)
}

fn take(heard: &Heard) -> Vec<String> {
    std::mem::take(&mut *heard.lock().unwrap())
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const MADE: &str = "SELECT count(*) FROM public.made";
const WRITTEN: &str = "SELECT count(*) FROM public.diary";

#[sqlx::test(migrations = false)]
async fn it_hears_of_every_caller_and_every_result(db: PgPool) {
    let (database, heard) = prepare(&db, (*db.connect_options()).clone()).await;
    let system = Caller::system("test");
    let owner = gate::staff(&db, &[]).await;

    let staff = Caller::staff(owner);
    let visitor = Caller::visitor("v1");
    for (caller, name) in [
        (&system, "system test".to_owned()),
        (&staff, format!("staff {owner} for {owner}")),
        (&visitor, "visitor v1".to_owned()),
    ] {
        database.execute(caller, &Make(7)).await.unwrap();
        let expected = format!("test.make by {name}: saved [\"test.record 7 made\"]");
        assert_eq!(take(&heard), [expected]);

        database.execute(caller, &Make(-1)).await.unwrap_err();
        assert_eq!(take(&heard), [format!("test.make by {name}: not_found []")]);
    }
    database.execute(&visitor, &Secret).await.unwrap_err();
    let refused = "test.secret by visitor v1: not_allowed needs kernel.maintain []";
    assert_eq!(take(&heard), [refused]);
}

#[sqlx::test(migrations = false)]
async fn an_agent_is_recorded_for_its_staff_member(db: PgPool) {
    let (database, heard) = prepare(&db, (*db.connect_options()).clone()).await;
    let owner = gate::staff(&db, &[]).await;
    let (_, key) = gate::agent(&db, owner, &[]).await;
    let agent = database.caller_of(&key).await.unwrap();

    database.execute(&agent, &Make(7)).await.unwrap();
    database.execute(&agent, &Make(-1)).await.unwrap_err();
    let start = format!("test.make by {agent} for {owner}: ");
    assert_eq!(
        take(&heard),
        [
            format!("{start}saved [\"test.record 7 made\"]"),
            format!("{start}not_found []")
        ]
    );

    // An app works for nobody.
    let (_, key) = gate::app(&db, &[]).await;
    let app = database.caller_of(&key).await.unwrap();
    database.execute(&app, &Make(7)).await.unwrap();
    database.execute(&app, &Make(-1)).await.unwrap_err();
    let start = format!("test.make by {app}: ");
    assert_eq!(
        take(&heard),
        [
            format!("{start}saved [\"test.record 7 made\"]"),
            format!("{start}not_found []")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_change_and_the_record_are_saved_together(db: PgPool) {
    let (database, _) = prepare(&db, (*db.connect_options()).clone()).await;
    let caller = Caller::system("test");
    sqlx::raw_sql("ALTER TABLE public.diary ADD CHECK (text NOT LIKE '%record 13 %')")
        .execute(&db)
        .await
        .unwrap();
    let full = CommandError::Conflict("the diary is full");
    assert_eq!(database.execute(&caller, &Make(FULL)).await, Err(full));
    database.execute(&caller, &Make(13)).await.unwrap_err();
    assert_eq!(
        (number(&db, MADE).await, number(&db, WRITTEN).await),
        (0, 0)
    );
    database.execute(&caller, &Make(14)).await.unwrap();
    assert_eq!(
        (number(&db, MADE).await, number(&db, WRITTEN).await),
        (1, 1)
    );
}

#[sqlx::test(migrations = false)]
async fn a_repeated_command_is_heard_and_a_dry_run_is_not(db: PgPool) {
    let (database, heard) = prepare(&db, (*db.connect_options()).clone()).await;
    let caller = Caller::system("test");
    database.dry_run(&caller, &Make(7)).await.unwrap();
    assert!(take(&heard).is_empty());

    let key = RetryKey::new("one").unwrap();
    for result in ["saved [\"test.record 7 made\"]", "repeated []"] {
        database
            .execute_once(&caller, &key, &Make(7))
            .await
            .unwrap();
        assert_eq!(
            take(&heard),
            [format!("test.make by system test: {result}")]
        );
    }
}

/// The connection is cut after PostgreSQL got the `COMMIT`, so nobody knows whether it was saved.
#[sqlx::test(migrations = false)]
async fn it_gets_the_entry_of_a_lost_answer(db: PgPool) {
    let options = support::proxy(&db.connect_options(), |_| Some(true)).await;
    let (database, heard) = prepare(&db, options).await;
    let result = database.execute(&Caller::system("test"), &Make(7)).await;
    assert_eq!(result, Err(CommandError::UnknownResult));
    let last = take(&heard).pop().unwrap();
    assert_eq!(last, "test.make by system test: unknown_result [] lost 1");
}

#[test]
fn two_recorders_stop_the_start() {
    let diary = |name| -> Box<dyn Module> {
        let heard = Heard::default();
        Box::new(Diary { name, heard })
    };
    let error = Registry::new(vec![diary("one"), diary("two")])
        .err()
        .unwrap();
    let (first, second) = ("one", "two");
    assert_eq!(error, RegistryError::TwoRecorders { first, second });
}

#[test]
fn two_reporters_stop_the_start() {
    struct Sends(&'static str);
    impl Reporter for Sends {
        fn send<'a>(&'a self, _: &'a [Report]) -> Sending<'a> {
            Box::pin(async { Ok(()) })
        }
    }
    impl Module for Sends {
        fn name(&self) -> &'static str {
            self.0
        }
        fn reporter(&self) -> Option<Arc<dyn Reporter>> {
            Some(Arc::new(Self(self.0)))
        }
    }
    let error = Registry::new(vec![Box::new(Sends("one")), Box::new(Sends("two"))]);
    let (first, second) = ("one", "two");
    let expected = RegistryError::TwoReporters { first, second };
    assert_eq!(error.err().unwrap(), expected);
}
