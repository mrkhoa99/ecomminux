//! A small gatekeeper with one table, because the framework itself knows no staff, apps or agents. Shared by several test
//! files.

#![allow(dead_code, reason = "not every test file needs everything")]

use std::collections::HashMap;
use std::sync::Arc;

use ecomminux_kernel::Module;
use ecomminux_kernel::access::{Answering, Decision, Gatekeeper, KeyKind, KeyOwner, Question};
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

pub(crate) struct Gate;

/// Call it before anybody else than the system does something.
pub(crate) async fn create(db: &PgPool) {
    let sql = "CREATE SCHEMA gate;
         CREATE TABLE gate.caller (
             id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, permissions text[] NOT NULL,
             works_for bigint, key text UNIQUE, active boolean NOT NULL DEFAULT true)";
    sqlx::raw_sql(sql).execute(db).await.unwrap();
}

async fn add(db: &PgPool, permissions: &[&str], works_for: Option<i64>, has_key: bool) -> i64 {
    let sql = "INSERT INTO gate.caller (permissions, works_for, key)
         VALUES ($1, $2, CASE WHEN $3 THEN 'key-' || gen_random_uuid() END) RETURNING id";
    let add = sqlx::query_scalar(sql).bind(permissions).bind(works_for);
    add.bind(has_key).fetch_one(db).await.unwrap()
}

async fn key(db: &PgPool, id: i64) -> String {
    let key = sqlx::query_scalar("SELECT key FROM gate.caller WHERE id = $1");
    key.bind(id).fetch_one(db).await.unwrap()
}

pub(crate) async fn staff(db: &PgPool, permissions: &[&str]) -> i64 {
    add(db, permissions, None, false).await
}

/// The ID and the access key.
pub(crate) async fn app(db: &PgPool, permissions: &[&str]) -> (i64, String) {
    let id = add(db, permissions, None, true).await;
    (id, key(db, id).await)
}

/// The ID and the access key.
pub(crate) async fn agent(db: &PgPool, works_for: i64, permissions: &[&str]) -> (i64, String) {
    let id = add(db, permissions, Some(works_for), true).await;
    (id, key(db, id).await)
}

/// Replaces all permissions of a caller.
pub(crate) async fn allow(db: &PgPool, id: i64, permissions: &[&str]) {
    let allow = sqlx::query("UPDATE gate.caller SET permissions = $2 WHERE id = $1").bind(id);
    allow.bind(permissions).execute(db).await.unwrap();
}

pub(crate) async fn switch_off(db: &PgPool, id: i64) {
    let off = sqlx::query("UPDATE gate.caller SET active = false WHERE id = $1");
    off.bind(id).execute(db).await.unwrap();
}

impl Module for Gate {
    fn name(&self) -> &'static str {
        "gate"
    }
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> {
        Some(Arc::new(Self))
    }
}

impl Gatekeeper for Gate {
    fn ask<'a>(
        &'a self,
        db: &'a mut PgConnection,
        question: Question<'a>,
    ) -> Answering<'a, Decision> {
        let sql = "SELECT coalesce(me.works_for, CASE WHEN me.key IS NULL THEN me.id END), coalesce($3 = ANY (me.permissions)
                 AND (boss.id IS NULL OR $3 = ANY (boss.permissions)), false)
             FROM gate.caller me LEFT JOIN gate.caller boss ON boss.id = me.works_for
             WHERE me.id = $1 AND me.active AND coalesce(boss.active, true)
                 AND ($2::bigint IS NULL) = (me.key IS NULL)";
        Box::pin(async move {
            let found: Option<(Option<i64>, bool)> = sqlx::query_as(sql)
                .bind(question.caller)
                .bind(question.key)
                .bind(question.permission)
                .fetch_optional(db)
                .await?;
            Ok(
                found.map_or_else(Decision::default, |(staff, allowed)| Decision {
                    known: true,
                    allowed,
                    staff,
                }),
            )
        })
    }

    fn owner_of<'a>(&'a self, db: &'a PgPool, key: &'a str) -> Answering<'a, Option<KeyOwner>> {
        Box::pin(async move {
            let sql = "SELECT id, works_for IS NOT NULL FROM gate.caller WHERE key = $1";
            let found: Option<(i64, bool)> =
                sqlx::query_as(sql).bind(key).fetch_optional(db).await?;
            Ok(found.map(|(caller, is_agent)| KeyOwner {
                caller,
                key: caller,
                kind: if is_agent {
                    KeyKind::Agent
                } else {
                    KeyKind::App
                },
            }))
        })
    }

    fn staff_behind<'a>(&'a self, db: &'a PgPool, caller: i64) -> Answering<'a, Option<i64>> {
        Box::pin(async move {
            let sql = "SELECT coalesce(works_for, CASE WHEN key IS NULL THEN id END)
                 FROM gate.caller WHERE id = $1";
            let staff: Option<Option<i64>> = sqlx::query_scalar(sql)
                .bind(caller)
                .fetch_optional(db)
                .await?;
            Ok(staff.flatten())
        })
    }

    fn names<'a>(&'a self, _: &'a PgPool, _: &'a [i64]) -> Answering<'a, HashMap<i64, String>> {
        Box::pin(async { Ok(HashMap::new()) })
    }
}
