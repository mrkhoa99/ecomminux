//! Answers the framework.

use std::collections::HashMap;

use ecomminux_kernel::access::{Answering, Decision, Gatekeeper, KeyOwner, Question};
use ecomminux_kernel::secret::fingerprint;
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

pub(crate) struct Gate;

impl Gatekeeper for Gate {
    /// An agent needs the permission itself, and so does the staff member it works for.
    fn ask<'a>(
        &'a self,
        db: &'a mut PgConnection,
        question: Question<'a>,
    ) -> Answering<'a, Decision> {
        Box::pin(async move {
            let found: Option<(Option<i64>, bool)> = sqlx::query_as(
                "SELECT CASE me.kind WHEN 'staff' THEN me.id ELSE me.works_for END, (
                     SELECT bool_and(EXISTS (
                         SELECT FROM access.caller_role g JOIN access.role r ON r.id = g.role_id
                         WHERE g.caller_id = who.id AND (r.owner OR EXISTS (
                             SELECT FROM access.role_permission p
                             WHERE p.role_id = r.id AND p.permission = $3))))
                     FROM (VALUES (me.id), (me.works_for)) who (id)
                     WHERE who.id IS NOT NULL)
                 FROM access.caller me
                 WHERE me.id = $1 AND me.active
                     AND (me.expires_at IS NULL OR me.expires_at > statement_timestamp())
                     AND CASE WHEN $2::bigint IS NULL THEN me.kind = 'staff' ELSE EXISTS (
                         SELECT FROM access.access_key k
                         WHERE k.id = $2 AND k.caller_id = me.id AND k.cancelled_at IS NULL
                             AND (k.expires_at IS NULL OR k.expires_at > statement_timestamp())) END
                     AND (me.works_for IS NULL OR EXISTS (
                         SELECT FROM access.caller s WHERE s.id = me.works_for AND s.active))",
            )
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
            let found: Option<(i64, i64, bool)> = sqlx::query_as(
                "SELECT c.id, k.id, c.kind = 'agent'
                 FROM access.access_key k JOIN access.caller c ON c.id = k.caller_id
                 WHERE k.fingerprint = $1",
            )
            .bind(fingerprint(key))
            .fetch_optional(db)
            .await?;
            Ok(found.map(|(caller, key, is_agent)| KeyOwner {
                caller,
                key,
                is_agent,
            }))
        })
    }

    fn staff_behind<'a>(&'a self, db: &'a PgPool, caller: i64) -> Answering<'a, Option<i64>> {
        Box::pin(async move {
            let sql = "SELECT CASE kind WHEN 'staff' THEN id ELSE works_for END
                 FROM access.caller WHERE id = $1";
            let staff: Option<Option<i64>> = sqlx::query_scalar(sql)
                .bind(caller)
                .fetch_optional(db)
                .await?;
            Ok(staff.flatten())
        })
    }

    fn names<'a>(
        &'a self,
        db: &'a PgPool,
        callers: &'a [i64],
    ) -> Answering<'a, HashMap<i64, String>> {
        Box::pin(async move {
            let sql = "SELECT id, name FROM access.caller WHERE id = ANY($1)";
            let names: Vec<(i64, String)> = sqlx::query_as(sql).bind(callers).fetch_all(db).await?;
            Ok(names.into_iter().collect())
        })
    }
}
