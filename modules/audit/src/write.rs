use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::record::{Ended, Recorder, Recording};
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

/// Writes one entry for each command.
///
/// Shoppers have none. They send most of the commands of a shop, and nobody asks who has put something into their
/// cart. The change log has their changes as those of everybody else.
pub(crate) struct Entries;

impl Recorder for Entries {
    fn saved<'a>(
        &'a self,
        db: &'a mut PgConnection,
        ended: Ended<'a>,
    ) -> Recording<'a, Option<i64>> {
        Box::pin(async move {
            if ended.caller.is_shopper() {
                return Ok(None);
            }
            Ok(Some(insert(db, &ended).await?))
        })
    }

    fn failed<'a>(
        &'a self,
        db: &'a PgPool,
        ended: Ended<'a>,
        lost: Option<i64>,
    ) -> Recording<'a, ()> {
        Box::pin(async move {
            if ended.caller.is_shopper() {
                return Ok(());
            }
            insert_failure(db, &ended, lost).await
        })
    }
}

async fn insert(db: &mut PgConnection, ended: &Ended<'_>) -> Result<i64, CommandError> {
    let changes = ended.changes;
    let kinds: Vec<_> = changes.iter().map(|change| change.kind).collect();
    let records: Vec<_> = changes.iter().map(|change| change.record_id).collect();
    let actions: Vec<_> = changes.iter().map(|change| change.action).collect();
    let id = sqlx::query_scalar(
        "WITH entry AS (
             INSERT INTO audit.entry (command, caller, staff_id, result, changes)
             VALUES ($1, $2, $3, $4, cardinality($5::text[]))
             RETURNING id
         ), entry_change AS (
             INSERT INTO audit.entry_change (entry_id, position, kind, record_id, action)
             SELECT entry.id, position, kind, record_id, action
             FROM entry, unnest($5::text[], $6::bigint[], $7::text[])
                 WITH ORDINALITY AS change (kind, record_id, action, position)
         )
         SELECT id FROM entry",
    )
    .bind(ended.command)
    .bind(ended.caller.to_string())
    .bind(ended.staff)
    .bind(ended.result)
    .bind(kinds)
    .bind(records)
    .bind(actions)
    .fetch_one(db)
    .await?;
    Ok(id)
}

/// `lost` is the entry of an attempt with an unknown result. If that attempt was saved, its entry stays and this one is
/// not written. PostgreSQL waits if the attempt is still open.
async fn insert_failure(
    db: &PgPool,
    ended: &Ended<'_>,
    lost: Option<i64>,
) -> Result<(), CommandError> {
    sqlx::query(
        "INSERT INTO audit.entry (id, command, caller, staff_id, result, missing, changes)
         OVERRIDING SYSTEM VALUE
         VALUES (coalesce($1, nextval(pg_get_serial_sequence('audit.entry', 'id'))), $2, $3, $4, $5, $6, 0)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(lost)
    .bind(ended.command)
    .bind(ended.caller.to_string())
    .bind(ended.staff)
    .bind(ended.result)
    .bind(ended.missing)
    .execute(db)
    .await?;
    Ok(())
}
