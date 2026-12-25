//! The log names the module whose hook refused or failed. This test has its own file, because
//! `tracing` shares settings between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::io::Write;
use std::sync::{Arc, Mutex};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::hook::{AdjustPlace, CheckPlace, Checking, Hook, Place};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;

/// Collects the log.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// The lines since the last call that are about hooks.
    fn take(&self) -> String {
        let log = String::from_utf8(std::mem::take(&mut *self.0.lock().unwrap())).unwrap();
        log.lines().filter(|line| line.contains("hook")).collect()
    }
}

const SAVE: CheckPlace<()> = CheckPlace::new("shop.save", "Before it is saved");
const PRICE: AdjustPlace<(), i64> =
    AdjustPlace::new("shop.price", "A price", |(), price| *price >= 0);

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn places(&self) -> Vec<Place> {
        vec![SAVE.into(), PRICE.into()]
    }
}

struct Other(&'static str, Hook);

impl Module for Other {
    fn name(&self) -> &'static str {
        self.0
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![self.1.clone()]
    }
}

struct Save;

impl Command for Save {
    const NAME: &'static str = "shop.save";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        SAVE.run(tx, &()).await
    }
}

fn registry(hooks: [Hook; 3]) -> Registry {
    let mut modules: Vec<Box<dyn Module>> = vec![Box::new(Shop)];
    for (name, hook) in ["one", "two", "three"].into_iter().zip(hooks) {
        modules.push(Box::new(Other(name, hook)));
    }
    Registry::new(modules).unwrap()
}

#[sqlx::test]
async fn the_log_names_the_place_and_the_module(db: PgPool) {
    async fn reads(mut check: Checking<'_, ()>) -> Result<(), CommandError> {
        sqlx::raw_sql("SELECT 1").execute(check.db().await?).await?;
        Ok(())
    }
    async fn refuses(mut check: Checking<'_, ()>) -> Result<(), CommandError> {
        check.refuse("name", "bad", "anna@example.com");
        Ok(())
    }
    async fn panics(_: Checking<'_, ()>) -> Result<(), CommandError> {
        panic!("on purpose")
    }
    async fn hides(mut check: Checking<'_, ()>) -> Result<(), CommandError> {
        drop(
            sqlx::raw_sql("SELECT 1 / 0")
                .execute(check.db().await?)
                .await,
        );
        Ok(())
    }
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .init();
    let options = db.connect_options();
    let allow = || Hook::check(&SAVE, reads);
    let run = async |middle: Hook| {
        let registry = registry([allow(), middle, allow()]);
        set_up(&registry, &options, &Status::new(&registry))
            .await
            .unwrap();
        let database = Database::new((*options).clone(), &registry);
        let result = database.execute(&Caller::system("test"), &Save).await;
        (result.map_err(|error| error.kind()), log.take())
    };
    let names = |log: &str, module: &str| {
        log.contains("place=\"shop.save\"") && log.contains(&format!("module=\"{module}\""))
    };

    assert_eq!(run(allow()).await, (Ok(()), String::new()));
    let (result, lines) = run(Hook::check(&SAVE, refuses)).await;
    assert_eq!(result, Err("invalid_input"));
    assert!(names(&lines, "two") && !names(&lines, "one"), "{lines}");
    assert!(!lines.contains("anna@example.com"), "{lines}");
    let (result, lines) = run(Hook::check(&SAVE, panics)).await;
    assert_eq!(result, Err("internal"));
    assert!(names(&lines, "two") && lines.contains("a panic"), "{lines}");
    // The third one meets the error first, but the log also names those before it.
    let (result, lines) = run(Hook::check(&SAVE, hides)).await;
    assert_eq!(result, Err("internal"));
    assert!(
        lines.contains("modules=[\"one\", \"two\", \"three\"]"),
        "{lines}"
    );

    // Too much discount in the middle. The last module would hide it.
    let minus = |amount| Hook::adjust(&PRICE, move |(), price| Ok(price - amount));
    let price = |hooks| PRICE.run(registry(hooks).hooks(), &(), 10);
    assert_eq!(price([minus(1), minus(2), minus(-5)]), Ok(12));
    assert_eq!(log.take(), "");
    let fails = Hook::adjust(&PRICE, |(), _| Err(CommandError::Conflict("on purpose")));
    let panics = Hook::adjust(&PRICE, |(), _| panic!("on purpose"));
    for wrong in [minus(20), fails, panics] {
        let error = price([minus(1), wrong, minus(-50)]).unwrap_err();
        assert_eq!(error.to_string(), "internal error");
        let lines = log.take();
        assert!(
            lines.contains("place=\"shop.price\" module=\"two\""),
            "{lines}"
        );
    }
}
