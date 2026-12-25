//! These tests need PostgreSQL. `#[sqlx::test]` gives each one its own database on the server in
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::time::Duration;

use ecomminux_kernel::{Migrator, Module, ModuleState, Registry, SetupError, Status, set_up};
use sqlx::migrate::{Migration, MigrationType};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, SqlSafeStr};

struct Fake {
    name: &'static str,
    needs: &'static [&'static str],
    changes: Vec<&'static str>,
}

impl Module for Fake {
    fn name(&self) -> &'static str {
        self.name
    }
    fn needs(&self) -> &'static [&'static str] {
        self.needs
    }
    fn migrations(&self) -> Option<Migrator> {
        let changes = self.changes.iter().zip(1..).map(|(sql, version)| {
            let sql = AssertSqlSafe(*sql).into_sql_str();
            Migration::new(version, "test".into(), MigrationType::Simple, sql, false)
        });
        Some(Migrator::with_migrations(changes.collect()))
    }
}

const ITEM: &str = "CREATE TABLE item (id bigint PRIMARY KEY); INSERT INTO item VALUES (1);";
const ITEM_NAME: &str = "ALTER TABLE item ADD COLUMN name text;";

fn catalog(changes: &[&'static str]) -> Fake {
    Fake {
        name: "catalog",
        needs: &[],
        changes: changes.to_vec(),
    }
}

/// `order` is a word that SQL uses, and it needs a table of `catalog`.
fn order() -> Fake {
    Fake {
        name: "order",
        needs: &["catalog"],
        changes: vec![
            "CREATE TABLE item (id bigint); INSERT INTO item SELECT id + 100 FROM catalog.item;",
        ],
    }
}

async fn start(db: &PgPool, modules: Vec<Fake>) -> (Result<(), SetupError>, Status) {
    let modules = modules.into_iter().map(|m| Box::new(m) as Box<dyn Module>);
    let registry = Registry::new(modules.collect()).unwrap();
    let status = Status::new(&registry);
    let result = set_up(&registry, &db.connect_options(), &status).await;
    (result, status)
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn first_start_sets_up_each_module_in_its_own_schema(db: PgPool) {
    // `order` is first in the list, and it would fail if `catalog` were not set up before it.
    let (result, status) = start(&db, vec![order(), catalog(&[ITEM])]).await;
    result.unwrap();
    assert!(status.all_ready());
    assert_eq!(number(&db, "SELECT id FROM catalog.item").await, 1);
    assert_eq!(number(&db, "SELECT id FROM \"order\".item").await, 101);
    // `sqlx::test` makes `_sqlx_migrations` itself, because this package has a `migrations` folder.
    let in_public = "SELECT count(*) FROM pg_tables
        WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'";
    assert_eq!(number(&db, in_public).await, 0);
}

#[sqlx::test]
async fn second_start_repeats_nothing_and_applies_only_new_changes(db: PgPool) {
    start(&db, vec![catalog(&[ITEM])]).await.0.unwrap();
    sqlx::query("INSERT INTO catalog.item VALUES (2)")
        .execute(&db)
        .await
        .unwrap();
    start(&db, vec![catalog(&[ITEM])]).await.0.unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM catalog.item").await, 2);

    start(&db, vec![catalog(&[ITEM, ITEM_NAME])])
        .await
        .0
        .unwrap();
    assert_eq!(number(&db, "SELECT count(name) FROM catalog.item").await, 0);
    assert_eq!(number(&db, "SELECT count(*) FROM catalog.item").await, 2);
}

#[sqlx::test]
async fn data_of_a_removed_module_stays(db: PgPool) {
    let both = vec![catalog(&[ITEM]), order()];
    start(&db, both).await.0.unwrap();
    start(&db, vec![catalog(&[ITEM])]).await.0.unwrap();
    assert_eq!(number(&db, "SELECT id FROM \"order\".item").await, 101);
}

#[sqlx::test]
async fn a_module_without_storage_is_ready(db: PgPool) {
    struct Empty;
    impl Module for Empty {
        fn name(&self) -> &'static str {
            "empty"
        }
    }
    let registry = Registry::new(vec![Box::new(Empty)]).unwrap();
    let status = Status::new(&registry);
    set_up(&registry, &db.connect_options(), &status)
        .await
        .unwrap();
    assert!(status.all_ready());
}

#[sqlx::test]
async fn an_edited_change_is_named(db: PgPool) {
    start(&db, vec![catalog(&[ITEM])]).await.0.unwrap();
    let (result, status) = start(&db, vec![catalog(&["SELECT 1"])]).await;
    let error = result.unwrap_err();
    assert!(matches!(
        error,
        SetupError::ChangeEdited {
            module: "catalog",
            change: 1
        }
    ));
    assert!(!status.all_ready());
}

#[sqlx::test]
async fn a_change_from_a_newer_program_is_named(db: PgPool) {
    start(&db, vec![catalog(&[ITEM, ITEM_NAME])])
        .await
        .0
        .unwrap();
    let error = start(&db, vec![catalog(&[ITEM])]).await.0.unwrap_err();
    assert!(matches!(
        error,
        SetupError::ChangeUnknown {
            module: "catalog",
            change: 2
        }
    ));
}

#[sqlx::test]
async fn a_failed_change_leaves_nothing_and_blocks_nobody(db: PgPool) {
    let bad = "CREATE TABLE half (id bigint); SELECT 1 / 0;";
    let mut later = order();
    later.needs = &[];
    let (result, status) = start(&db, vec![catalog(&[ITEM, bad]), later]).await;
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("module \"catalog\", storage change 2 failed")
            && message.contains("division by zero"),
        "{message}"
    );
    let states: Vec<_> = status.modules().iter().map(|m| m.state).collect();
    assert_eq!(states, [ModuleState::SettingUp, ModuleState::Waiting]);
    // Change 1 stays, and change 2 left neither a table nor a row in the history.
    assert_eq!(number(&db, "SELECT id FROM catalog.item").await, 1);
    let half = "SELECT count(*) FROM pg_tables WHERE tablename = 'half'";
    assert_eq!(number(&db, half).await, 0);
    let history = "SELECT count(*) FROM catalog._migrations";
    assert_eq!(number(&db, history).await, 1);

    // The corrected program must not wait for a lock that the failed one left behind.
    let retry = start(&db, vec![catalog(&[ITEM, ITEM_NAME]), order()]);
    let (result, _) = tokio::time::timeout(Duration::from_secs(10), retry)
        .await
        .expect("setup is blocked by the failed start");
    result.unwrap();
}

#[sqlx::test]
async fn five_copies_at_once_apply_each_change_once(db: PgPool) {
    for round in 0..100 {
        let mut copies = tokio::task::JoinSet::new();
        for _ in 0..5 {
            let db = db.clone();
            let modules = vec![order(), catalog(&[ITEM, ITEM_NAME])];
            copies.spawn(async move { start(&db, modules).await.0 });
        }
        while let Some(result) = copies.join_next().await {
            result.unwrap().unwrap();
        }
        // A repeated change would fail on CREATE TABLE. Count the rows as well.
        let rows = "SELECT (SELECT count(*) FROM catalog.item) * 1000
            + (SELECT count(*) FROM \"order\".item) * 100
            + (SELECT count(*) FROM catalog._migrations) * 10
            + (SELECT count(*) FROM \"order\"._migrations)";
        assert_eq!(number(&db, rows).await, 1121, "round {round}");
        sqlx::raw_sql("DROP SCHEMA catalog CASCADE; DROP SCHEMA \"order\" CASCADE")
            .execute(&db)
            .await
            .unwrap();
    }
}
