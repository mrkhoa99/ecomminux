//! What a command would do. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "support/gate.rs"]
mod gate;
#[path = "support/notes.rs"]
mod notes;

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, Permission};
use ecomminux_kernel::command::{
    Command, CommandError, Database, DryRun, PlannedChange, Problems, Tx, Version,
};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use notes::Notes;
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");
const EDIT: Permission = Permission::new("shop.edit", "Edit");

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
}

async fn prepare(db: &PgPool) -> (Database, Notes) {
    let notes = Notes::default();
    let registry = Registry::new(vec![
        Box::new(Shop),
        Box::new(notes.clone()),
        Box::new(gate::Gate),
    ])
    .unwrap();
    let options = (*db.connect_options()).clone();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    sqlx::raw_sql(
        "CREATE SCHEMA shop;
         CREATE TABLE shop.item (id bigint PRIMARY KEY, name text NOT NULL, version bigint NOT NULL DEFAULT 1);
         CREATE TABLE shop.part (item bigint REFERENCES shop.item DEFERRABLE INITIALLY DEFERRED);",
    )
    .execute(db)
    .await
    .unwrap();
    (Database::new(options, &registry), notes)
}

/// Every row of every table. It has no IDs of transactions, because those also grow for a dry run.
async fn everything(db: &PgPool) -> Vec<String> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('SELECT %L || t::text FROM %I.%I t', relname, nspname, relname)
         FROM pg_class c JOIN pg_namespace n ON n.oid = relnamespace
         WHERE relkind = 'r' AND nspname IN ('kernel', 'shop') ORDER BY nspname, relname",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert!(tables.len() > 13);
    let mut all = Vec::new();
    for sql in tables {
        let rows = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql));
        all.extend(rows.fetch_all(db).await.unwrap());
    }
    all.sort();
    all
}

#[derive(Clone, Copy, Debug)]
enum How {
    Good,
    Invalid,
    Conflict,
    Internal,
    Constraint,
    Silent,
}

struct AddItem(i64, How);

impl Command for AddItem {
    const NAME: &'static str = "shop.add_item";
    const ACCESS: Access = Access::Needs(&EDIT);
    const LIMIT: Duration = Duration::from_secs(3);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        let is_valid = !matches!(self.1, How::Invalid);
        problems.check(is_valid, "name", "required", "Enter a name");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        sqlx::query("INSERT INTO shop.item (id, name) VALUES ($1, 'a')")
            .bind(self.0)
            .execute(tx.db())
            .await?;
        tx.clear("shop.item");
        match self.1 {
            How::Conflict => return Err(CommandError::Conflict("on purpose")),
            How::Internal => return Err(CommandError::internal("a mistake")),
            // It is checked at the end of the transaction.
            How::Constraint => {
                sqlx::query("INSERT INTO shop.part VALUES (0)")
                    .execute(tx.db())
                    .await?;
            }
            How::Silent => return Ok(0),
            How::Good | How::Invalid => {}
        }
        tx.record("shop.item", self.0, "created");
        tx.run(&Rename(self.0)).await?;
        Ok(self.0)
    }
}

struct Rename(i64);

impl Command for Rename {
    const NAME: &'static str = "shop.rename";
    const ACCESS: Access = Access::Public;
    type Output = Version;

    async fn run(&self, tx: &mut Tx) -> Result<Version, CommandError> {
        let sql = "UPDATE shop.item SET name = 'b', version = version + 1 WHERE id = $1 RETURNING version";
        let version = sqlx::query_scalar(sql).bind(self.0).fetch_one(tx.db());
        let version = version.await?;
        tx.record("shop.item", self.0, "renamed");
        Ok(version)
    }
}

/// SC-001 and SC-002: the dry run comes first, and then the real one.
#[sqlx::test]
async fn it_says_what_happens_and_saves_nothing(db: PgPool) {
    let (database, notes) = prepare(&db).await;
    let before = everything(&db).await;
    for how in [
        How::Good,
        How::Invalid,
        How::Conflict,
        How::Internal,
        How::Constraint,
        How::Silent,
    ] {
        let command = AddItem(7, how);
        let dry = database.dry_run(&TEST, &command).await;
        assert_eq!(everything(&db).await, before, "{how:?}");
        assert!(notes.take().is_empty(), "{how:?}");
        if let How::Good = how {
            let change = |action| PlannedChange {
                kind: "shop.item",
                record_id: 7,
                action,
            };
            let changes = vec![change("created"), change("renamed")];
            assert_eq!(dry, Ok(DryRun { output: 7, changes }));
            continue;
        }
        let real = database.execute(&TEST, &command).await;
        assert_eq!(dry.unwrap_err(), real.unwrap_err(), "{how:?}");
        // The last thing it hears is the failure, also if a constraint fails after it heard that all is well.
        let lines = notes.take();
        assert!(!lines.last().unwrap().ends_with(": saved"), "{lines:?}");
    }

    database
        .execute(&TEST, &AddItem(7, How::Good))
        .await
        .unwrap();
    let log =
        "SELECT record_id || ' ' || action FROM kernel.change WHERE kind = 'shop.item' ORDER BY id";
    let log: Vec<String> = sqlx::query_scalar(log).fetch_all(&db).await.unwrap();
    assert_eq!(log, ["7 created", "7 renamed"]);
    // It sees what is there now.
    let twice = database.dry_run(&TEST, &AddItem(7, How::Good)).await;
    assert!(twice.is_err());
}

#[sqlx::test]
async fn it_needs_the_permission(db: PgPool) {
    let (database, notes) = prepare(&db).await;
    gate::create(&db).await;
    let staff = gate::staff(&db, &[]).await;
    for (caller, name) in [
        (Caller::visitor("a"), "visitor a".to_owned()),
        (Caller::staff(staff), format!("staff {staff} for {staff}")),
    ] {
        let refused = database.dry_run(&caller, &AddItem(1, How::Good)).await;
        assert!(
            matches!(refused, Err(CommandError::NotAllowed(_))),
            "{refused:?}"
        );
        let line = format!("shop.add_item by {name}: not_allowed");
        assert_eq!(notes.take(), [line]);
    }
}

/// A row that a dry run has locked is free again at once.
#[sqlx::test]
async fn it_keeps_no_locks(db: PgPool) {
    let (database, _) = prepare(&db).await;
    database
        .execute(&TEST, &AddItem(1, How::Good))
        .await
        .unwrap();
    for _ in 0..30 {
        assert!(database.dry_run(&TEST, &Rename(1)).await.is_ok());
        let sql = "SELECT version FROM shop.item WHERE id = 1 FOR UPDATE NOWAIT";
        let version: i64 = sqlx::query_scalar(sql).fetch_one(&db).await.unwrap();
        assert_eq!(version, 2);
    }
}
