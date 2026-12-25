use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::{Postgres, QueryBuilder};
use tokio::time::timeout;

use super::{AuditChange, AuditEntry, AuditSearch, READ_AUDIT};
use crate::access::Caller;
use crate::command::{CommandError, Database, Problems, Temporary};

/// Changed records in one answer. One command can have many thousands.
const CHANGES: i64 = 100;

const WITHIN: Duration = Duration::from_secs(5);

/// The last time that PostgreSQL and the programs that show it agree on: the end of the year 9999.
const LAST_MICROSECOND: i64 = 253_402_300_799_999_999;

type Row = (
    i64,
    i64,
    String,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    String,
    Option<String>,
    i64,
    Vec<String>,
    Vec<i64>,
    Vec<String>,
);

impl Database {
    /// Finds entries of the audit record, newest first. The caller needs
    /// [`READ_AUDIT`](crate::audit::READ_AUDIT). For the next page, set
    /// [`before`](AuditSearch::before) to the ID of the last entry.
    pub async fn audit(
        &self,
        caller: &Caller,
        search: &AuditSearch,
    ) -> Result<Vec<AuditEntry>, CommandError> {
        self.check(caller, &READ_AUDIT).await?;
        let mut problems = Problems::default();
        let valid = (1..=100).contains(&search.limit);
        problems.check(valid, "limit", "invalid", "Enter 1 to 100");
        problems.into_result()?;
        self.find_audit(search).await
    }

    /// Without the checks of [`audit`](Self::audit).
    pub(crate) async fn find_audit(
        &self,
        search: &AuditSearch,
    ) -> Result<Vec<AuditEntry>, CommandError> {
        let mut sql = query(search);
        let rows: Vec<Row> = within(sql.build_query_as().fetch_all(self.read())).await?;
        Ok(rows.into_iter().map(entry).collect())
    }

    /// The changed records of one entry, in the order in which the command named them. It skips
    /// `skip` of them and gives the next 100 at most. The caller needs
    /// [`READ_AUDIT`](crate::audit::READ_AUDIT).
    pub async fn audit_changes(
        &self,
        caller: &Caller,
        entry: i64,
        skip: i64,
    ) -> Result<Vec<AuditChange>, CommandError> {
        self.check(caller, &READ_AUDIT).await?;
        self.find_changes(entry, skip, CHANGES).await
    }

    /// Without the check of [`audit_changes`](Self::audit_changes).
    pub(crate) async fn find_changes(
        &self,
        entry: i64,
        skip: i64,
        limit: i64,
    ) -> Result<Vec<AuditChange>, CommandError> {
        let rows = sqlx::query_as(
            "SELECT kind, record_id, action FROM kernel.audit_change
             WHERE audit_id = $1 AND position > $2 ORDER BY position LIMIT $3",
        )
        .bind(entry)
        .bind(skip)
        .bind(limit)
        .fetch_all(self.read());
        Ok(within(rows).await?.into_iter().map(change).collect())
    }
}

async fn within<T>(work: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, CommandError> {
    let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
    Ok(timeout(WITHIN, work).await.map_err(too_late)??)
}

/// Contains only the filters that are set, so PostgreSQL can choose the right index.
fn query(search: &AuditSearch) -> QueryBuilder<Postgres> {
    let mut sql = QueryBuilder::new("WITH page AS (SELECT * FROM kernel.audit a WHERE true");
    if let Some(caller) = &search.caller {
        sql.push(" AND a.caller = ").push_bind(caller.clone());
    }
    if let Some(staff) = search.staff {
        sql.push(" AND a.staff_id = ").push_bind(staff);
    }
    if let Some(command) = &search.command {
        sql.push(" AND a.command = ").push_bind(command.clone());
    }
    if let Some(result) = &search.result {
        sql.push(" AND a.result = ").push_bind(result.clone());
    }
    if let Some((kind, id)) = &search.record {
        sql.push(" AND a.id IN (SELECT audit_id FROM kernel.audit_change WHERE kind = ")
            .push_bind(kind.clone())
            .push(" AND record_id = ")
            .push_bind(*id)
            .push(")");
    }
    for (compare, time) in [(" >= ", search.since), (" < ", search.until)] {
        if let Some(time) = time {
            sql.push(" AND a.ended_at")
                .push(compare)
                .push("timestamptz 'epoch' + interval '1 microsecond' * ")
                .push_bind(microseconds(time));
        }
    }
    if let Some(before) = search.before {
        sql.push(" AND (a.ended_at, a.id) < (SELECT ended_at, id FROM kernel.audit WHERE id = ")
            .push_bind(before)
            .push(")");
    }
    sql.push(" ORDER BY a.ended_at DESC, a.id DESC LIMIT ")
        .push_bind(i64::from(search.limit))
        // Only staff, apps and agents have a name. A visitor can have any text as its ID.
        .push(
            ") SELECT p.id, (extract(epoch FROM p.ended_at) * 1000000)::bigint, p.command,
                 p.caller, c.name, p.staff_id, s.name, p.result, p.missing, p.changes,
                 d.kinds, d.records, d.actions
             FROM page p
             LEFT JOIN kernel.caller c ON c.id = CASE
                 WHEN p.caller ~ '^(staff|app|agent) [0-9]+$'
                 THEN split_part(p.caller, ' ', 2)::bigint END
             LEFT JOIN kernel.caller s ON s.id = p.staff_id
             CROSS JOIN LATERAL (
                 SELECT coalesce(array_agg(kind ORDER BY position), '{}') AS kinds,
                     coalesce(array_agg(record_id ORDER BY position), '{}') AS records,
                     coalesce(array_agg(action ORDER BY position), '{}') AS actions
                 FROM kernel.audit_change WHERE audit_id = p.id AND position <= ",
        )
        .push_bind(CHANGES)
        .push(") d ORDER BY p.ended_at DESC, p.id DESC");
    sql
}

fn microseconds(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_micros()).map_or(LAST_MICROSECOND, |n| n.min(LAST_MICROSECOND))
}

#[rustfmt::skip]
fn entry(
    (id, ended_at, command, caller, caller_name, staff, staff_name, result, missing, change_count,
     kinds, records, actions): Row,
) -> AuditEntry {
    let changes = kinds.into_iter().zip(records).zip(actions);
    AuditEntry {
        id,
        ended_at: UNIX_EPOCH + Duration::from_micros(ended_at.unsigned_abs()),
        command,
        caller,
        caller_name,
        staff,
        staff_name,
        result,
        missing,
        changes: changes.map(|((kind, record), action)| change((kind, record, action))).collect(),
        change_count,
    }
}

fn change((kind, record_id, action): (String, i64, String)) -> AuditChange {
    AuditChange {
        kind,
        record_id,
        action,
    }
}
