//! Checks and adjustments of other modules. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Temporary, Tx};
use ecomminux_kernel::hook::{AdjustPlace, CheckPlace, Checking, Hook, Place};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use serde::Serialize;
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");

const SAVE: CheckPlace<Save> = CheckPlace::new("shop.save", "Before an item is saved");
const PART: CheckPlace<u8> = CheckPlace::new("shop.part", "In a nested command");
const EMPTY: CheckPlace<Save> = CheckPlace::new("shop.empty", "Nobody joins in");
const FORGOTTEN: CheckPlace<Save> = CheckPlace::new("shop.forgotten", "Not in the list");
const TEXT: AdjustPlace<u8, String> =
    AdjustPlace::new("shop.text", "A text", |_, text| text.len() < 20);

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn places(&self) -> Vec<Place> {
        vec![SAVE.into(), PART.into(), EMPTY.into(), TEXT.into()]
    }
}

struct Other {
    name: &'static str,
    needs: &'static [&'static str],
    hooks: Vec<Hook>,
}

impl Module for Other {
    fn name(&self) -> &'static str {
        self.name
    }
    fn needs(&self) -> &'static [&'static str] {
        self.needs
    }
    fn hooks(&self) -> Vec<Hook> {
        self.hooks.clone()
    }
}

fn other(name: &'static str, hooks: Vec<Hook>) -> Box<dyn Module> {
    let needs = &[];
    Box::new(Other { name, needs, hooks })
}

/// Writes an item, runs the checks, and writes it again.
#[derive(Clone, Default, Serialize)]
struct Save {
    id: i64,
    ignore_refusal: bool,
    place_forgotten: bool,
}

impl Command for Save {
    const NAME: &'static str = "shop.save";
    const ACCESS: Access = Access::Public;
    const LIMIT: Duration = Duration::from_secs(3);
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        sqlx::query("INSERT INTO item VALUES ($1, false)")
            .bind(self.id)
            .execute(tx.db())
            .await?;
        EMPTY.run(tx, self).await?;
        if self.place_forgotten {
            FORGOTTEN.run(tx, self).await?;
        }
        let checked = SAVE.run(tx, self).await;
        if !self.ignore_refusal {
            checked?;
        }
        sqlx::query("UPDATE item SET done = true WHERE id = $1")
            .bind(self.id)
            .execute(tx.db())
            .await?;
        tx.record("shop.item", self.id, "saved");
        Ok(self.id)
    }
}

/// Runs another command with its own place.
struct SaveBoth(Save);

impl Command for SaveBoth {
    const NAME: &'static str = "shop.save_both";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.run(&self.0).await?;
        PART.run(tx, &7).await?;
        tx.nothing_to_record();
        Ok(())
    }
}

fn save(id: i64) -> Save {
    Save {
        id,
        ..Save::default()
    }
}

async fn start(db: &PgPool, others: Vec<Box<dyn Module>>) -> Database {
    let mut modules: Vec<Box<dyn Module>> = vec![Box::new(Shop)];
    modules.extend(others);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS item (id bigint PRIMARY KEY, done bool NOT NULL)")
        .execute(db)
        .await
        .unwrap();
    Database::new((*options).clone(), &registry)
}

/// The saved items. All of them must be complete.
async fn items(db: &PgPool) -> HashSet<i64> {
    let items: Vec<(i64, bool)> = sqlx::query_as("SELECT id, done FROM item")
        .fetch_all(db)
        .await
        .unwrap();
    assert!(items.iter().all(|(_, done)| *done));
    items.into_iter().map(|(id, _)| id).collect()
}

async fn allow(_: Checking<'_, Save>) -> Result<(), CommandError> {
    Ok(())
}

/// Refuses even IDs.
async fn refuse_even(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
    if check.input.id % 2 == 0 {
        check.refuse("id", "even", "Enter an odd ID");
    }
    Ok(())
}

/// The same, with the data and `CommandError::Invalid`.
async fn refuse_even_items(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
    let even: bool = sqlx::query_scalar("SELECT id % 2 = 0 FROM item WHERE id = $1 AND NOT done")
        .bind(check.input.id)
        .fetch_one(check.db().await?)
        .await?;
    if even {
        let mut problems = ecomminux_kernel::command::Problems::default();
        problems.add("item", "even", "The item has an even ID");
        return Err(CommandError::Invalid(problems));
    }
    Ok(())
}

#[sqlx::test]
async fn the_reasons_of_all_checks_are_given_together(db: PgPool) {
    let checks = || {
        vec![
            other("a", vec![Hook::check(&SAVE, refuse_even)]),
            other("b", vec![Hook::check(&SAVE, allow)]),
            other("c", vec![Hook::check(&SAVE, refuse_even_items)]),
        ]
    };
    let database = start(&db, checks()).await;
    assert_eq!(database.execute(&TEST, &save(1)).await, Ok(1));
    let refused = database.execute(&TEST, &save(2)).await.unwrap_err();
    let CommandError::Invalid(problems) = refused else {
        panic!("{refused:?}")
    };
    let fields: Vec<_> = problems.iter().map(|p| (&*p.field, p.code)).collect();
    assert_eq!(fields, [("id", "even"), ("item", "even")]);
    assert_eq!(items(&db).await, HashSet::from([1]));

    // Without the other modules, the command works as before.
    let database = start(&db, vec![]).await;
    assert_eq!(database.execute(&TEST, &save(2)).await, Ok(2));
}

#[sqlx::test]
async fn a_check_cannot_change_data(db: PgPool) {
    async fn try_sql(
        mut check: Checking<'_, Save>,
        before: &'static str,
        sql: &'static str,
    ) -> Result<(), CommandError> {
        let db = check.db().await?;
        sqlx::raw_sql(before).execute(&mut *db).await?;
        sqlx::raw_sql(sql).execute(&mut *db).await?;
        Ok(())
    }
    async fn update(check: Checking<'_, Save>) -> Result<(), CommandError> {
        try_sql(check, "SELECT 1", "UPDATE item SET id = 99").await
    }
    async fn lock(check: Checking<'_, Save>) -> Result<(), CommandError> {
        try_sql(check, "SELECT 1", "SELECT * FROM item FOR UPDATE").await
    }
    async fn switch(check: Checking<'_, Save>) -> Result<(), CommandError> {
        let off = "SET LOCAL transaction_read_only = off";
        try_sql(check, "SELECT * FROM item", off).await
    }
    for (id, check) in [
        (1, Hook::check(&SAVE, update)),
        (2, Hook::check(&SAVE, lock)),
        (3, Hook::check(&SAVE, switch)),
    ] {
        // Also when another check has opened the connection before.
        let reader = Hook::check(&SAVE, refuse_even_items);
        for hooks in [vec![check.clone()], vec![reader, check]] {
            let database = start(&db, vec![other("a", hooks)]).await;
            let result = database.execute(&TEST, &save(id * 2 - 1)).await;
            assert_eq!(result.unwrap_err().kind(), "internal", "{id}");
        }
    }
    assert!(items(&db).await.is_empty());
}

#[sqlx::test]
async fn a_mistake_in_a_check_saves_nothing(db: PgPool) {
    async fn error(_: Checking<'_, Save>) -> Result<(), CommandError> {
        Err(CommandError::internal("secret"))
    }
    async fn conflict(_: Checking<'_, Save>) -> Result<(), CommandError> {
        Err(CommandError::Conflict("secret"))
    }
    async fn panics(_: Checking<'_, Save>) -> Result<(), CommandError> {
        panic!("secret")
    }
    async fn hides(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
        let _ = sqlx::raw_sql("SELECT 1 / 0")
            .execute(check.db().await?)
            .await;
        Ok(())
    }
    async fn no_reason(_: Checking<'_, Save>) -> Result<(), CommandError> {
        Err(CommandError::Invalid(Default::default()))
    }
    for check in [
        Hook::check(&SAVE, no_reason),
        Hook::check(&SAVE, error),
        Hook::check(&SAVE, conflict),
        Hook::check(&SAVE, panics),
        Hook::check(&SAVE, hides),
    ] {
        let database = start(&db, vec![other("a", vec![check])]).await;
        for ignore_refusal in [false, true] {
            let save = Save {
                ignore_refusal,
                ..save(1)
            };
            let error = database.execute(&TEST, &save).await.unwrap_err();
            assert_eq!(error.kind(), "internal");
            assert_eq!(error.to_string(), "internal error");
        }
    }
    // A command cannot ignore a refusal, and a place that is not listed is noticed.
    let checks = vec![other("a", vec![Hook::check(&SAVE, refuse_even)])];
    let database = start(&db, checks).await;
    let ignores = Save {
        ignore_refusal: true,
        ..save(2)
    };
    let forgotten = Save {
        place_forgotten: true,
        ..save(1)
    };
    for save in [ignores, forgotten] {
        let error = database.execute(&TEST, &save).await.unwrap_err();
        assert_eq!(error.kind(), "internal");
    }
    assert!(items(&db).await.is_empty());
}

#[sqlx::test]
async fn hooks_run_again_with_a_new_attempt_but_not_for_a_repeat(db: PgPool) {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    async fn busy_once(_: Checking<'_, Save>) -> Result<(), CommandError> {
        match RUNS.fetch_add(1, Ordering::SeqCst) {
            0 => Err(CommandError::Temporary(Temporary::Busy)),
            _ => Ok(()),
        }
    }
    let checks = vec![other("a", vec![Hook::check(&SAVE, busy_once)])];
    let database = start(&db, checks).await;
    let key = RetryKey::new("1").unwrap();
    for repeated in [false, true] {
        let answer = database.execute_once(&TEST, &key, &save(1)).await.unwrap();
        assert_eq!((answer.output, answer.repeated), (1, repeated));
        assert_eq!(RUNS.load(Ordering::SeqCst), 2);
    }
}

#[sqlx::test]
async fn a_slow_check_counts_for_the_limit_of_the_command(db: PgPool) {
    async fn slow(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
        sqlx::raw_sql("SELECT pg_sleep(20)")
            .execute(check.db().await?)
            .await?;
        Ok(())
    }
    let database = start(&db, vec![other("a", vec![Hook::check(&SAVE, slow)])]).await;
    let begin = Instant::now();
    let error = database.execute(&TEST, &save(1)).await.unwrap_err();
    assert_eq!(error, CommandError::Temporary(Temporary::TimeLimit));
    assert!(begin.elapsed() < Duration::from_secs(6));
    assert!(items(&db).await.is_empty());
}

#[sqlx::test]
async fn a_nested_command_runs_its_own_place(db: PgPool) {
    async fn refuse_part(mut check: Checking<'_, u8>) -> Result<(), CommandError> {
        assert_eq!(check.caller().to_string(), "system test");
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM item WHERE done")
            .fetch_one(check.db().await?)
            .await?;
        if count > 1 {
            check.refuse("part", "too_many", "Only one item is allowed");
        }
        Ok(())
    }
    let hooks = vec![
        Hook::check(&SAVE, refuse_even_items),
        Hook::check(&PART, refuse_part),
    ];
    let database = start(&db, vec![other("a", hooks)]).await;
    let run = async |id| database.execute(&TEST, &SaveBoth(save(id))).await;
    assert_eq!(run(1).await, Ok(()));
    for (id, field) in [(2, "item"), (3, "part")] {
        let error = run(id).await.unwrap_err();
        let CommandError::Invalid(problems) = error else {
            panic!("{error:?}")
        };
        assert_eq!(problems.iter().next().unwrap().field, field);
    }
    assert_eq!(items(&db).await, HashSet::from([1]));
}

#[sqlx::test]
async fn a_thousand_commands_are_saved_only_after_all_checks(db: PgPool) {
    static LAST_CHECKS: AtomicU32 = AtomicU32::new(0);
    /// A number that looks random, but is the same for each attempt.
    fn dice(id: i64, salt: i64) -> i64 {
        (id * 7919 + salt * 104_729) % 97 % 10
    }
    async fn first(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
        match dice(check.input.id, 1) {
            0 => check.refuse("id", "first", "Refused"),
            1 => return Err(CommandError::internal("on purpose")),
            2 => drop(
                sqlx::raw_sql("SELECT 1 / 0")
                    .execute(check.db().await?)
                    .await,
            ),
            _ => {}
        }
        Ok(())
    }
    async fn last(mut check: Checking<'_, Save>) -> Result<(), CommandError> {
        let found: i64 = sqlx::query_scalar("SELECT count(*) FROM item WHERE id = $1")
            .bind(check.input.id)
            .fetch_one(check.db().await?)
            .await?;
        assert_eq!(found, 1);
        LAST_CHECKS.fetch_add(1, Ordering::SeqCst);
        if dice(check.input.id, 2) == 0 {
            check.refuse("id", "last", "Refused");
        }
        Ok(())
    }
    let checks = vec![
        other("a", vec![Hook::check(&SAVE, first)]),
        other("b", vec![Hook::check(&SAVE, last)]),
    ];
    let database = start(&db, checks).await;
    let tasks: Vec<_> = (0..10)
        .map(|worker| {
            let database = database.clone();
            tokio::spawn(async move {
                let mut saved = HashSet::new();
                for id in (0..1000).filter(|id| id % 10 == worker) {
                    if database.execute(&TEST, &save(id)).await.is_ok() {
                        saved.insert(id);
                    }
                }
                saved
            })
        })
        .collect();
    let mut answered = HashSet::new();
    for task in tasks {
        answered.extend(task.await.unwrap());
    }
    let expected: HashSet<i64> = (0..1000)
        .filter(|id| dice(*id, 1) > 2 && dice(*id, 2) != 0)
        .collect();
    assert!((300..900).contains(&expected.len()));
    assert_eq!(answered, expected);
    assert_eq!(items(&db).await, expected);
    assert!(LAST_CHECKS.load(Ordering::SeqCst) as usize >= expected.len());
}

const NAMES: [&str; 4] = ["a", "b", "c", "d"];

/// Every order of four things.
fn orders() -> Vec<[usize; 4]> {
    let mut orders = Vec::new();
    for n in 0..256 {
        let order = [n / 64, n / 16 % 4, n / 4 % 4, n % 4];
        if order.iter().collect::<HashSet<_>>().len() == 4 {
            orders.push(order);
        }
    }
    orders
}

/// A module that adds its name, once with a check and twice with an adjustment. If `needs_d`, the
/// module `a` needs the module `d`.
fn adds_name(name: &'static str, needs_d: bool) -> Box<dyn Module> {
    let check = move |mut check: Checking<'_, Save>| {
        check.refuse(name, "name", "Refused");
        std::future::ready(Ok(()))
    };
    let add = move |_: &u8, text: String| Ok(text + name);
    let again = move |_: &u8, text: String| Ok(text + "'");
    Box::new(Other {
        name,
        needs: if needs_d && name == "a" { &["d"] } else { &[] },
        hooks: vec![
            Hook::check(&SAVE, check),
            Hook::adjust(&TEXT, add),
            Hook::adjust(&TEXT, again),
        ],
    })
}

#[sqlx::test]
async fn every_order_of_modules_gives_the_order_in_the_list(db: PgPool) {
    assert_eq!(orders().len(), 24);
    start(&db, vec![]).await;
    for needs_d in [false, true] {
        for order in orders() {
            let mut names: Vec<_> = order.iter().map(|n| NAMES[*n]).collect();
            let modules = names.iter().map(|name| adds_name(name, needs_d));
            // The owner of the places comes last on purpose.
            let modules = modules.chain([Box::new(Shop) as Box<dyn Module>]).collect();
            let registry = Registry::new(modules).unwrap();
            if needs_d {
                let at = |names: &[&str], name| names.iter().position(|n| *n == name).unwrap();
                let (a, d) = (at(&names, "a"), at(&names, "d"));
                if a < d {
                    // `a` waits until `d` is done.
                    names.remove(a);
                    names.insert(d, "a");
                }
            }
            let place = |name| registry.hooks().iter().find(|p| p.place().name() == name);
            let listed: Vec<_> = place("shop.save").unwrap().modules().collect();
            assert_eq!(listed, names);
            let twice: Vec<_> = place("shop.text").unwrap().modules().collect();
            let expected: Vec<_> = names.iter().flat_map(|name| [*name, *name]).collect();
            assert_eq!(twice, expected);

            let text = TEXT.run(registry.hooks(), &1, String::new()).unwrap();
            assert_eq!(text, names.join("'") + "'");
            let database = Database::new((*db.connect_options()).clone(), &registry);
            let error = database.execute(&TEST, &save(1)).await.unwrap_err();
            let CommandError::Invalid(problems) = error else {
                panic!("{error:?}")
            };
            let ran: Vec<_> = problems.iter().map(|p| &*p.field).collect();
            assert_eq!(ran, names);
        }
    }
}

/// Run it with `--release -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn how_much_time_places_add(db: PgPool) {
    struct Many;
    impl Command for Many {
        const NAME: &'static str = "shop.many";
        const ACCESS: Access = Access::Public;
        type Output = [Duration; 2];
        async fn run(&self, tx: &mut Tx) -> Result<[Duration; 2], CommandError> {
            tx.nothing_to_record();
            let save = save(1);
            let begin = Instant::now();
            for _ in 0..10_000 {
                EMPTY.run(tx, &save).await?;
            }
            let empty = begin.elapsed() / 10_000;
            let begin = Instant::now();
            for _ in 0..10_000 {
                SAVE.run(tx, &save).await?;
            }
            Ok([empty, begin.elapsed() / 10_000])
        }
    }
    let ten = (0..10).map(|_| Hook::check(&SAVE, allow)).collect();
    let database = start(&db, vec![other("a", ten)]).await;
    let [empty, ten] = database.execute(&TEST, &Many).await.unwrap();
    println!("a place without hooks: {empty:?}, with ten: {ten:?}");
}
