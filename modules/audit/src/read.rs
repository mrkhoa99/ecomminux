use std::collections::HashMap;
use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database, Problems, Temporary};
use sqlx::{Postgres, QueryBuilder};
use tokio::time::timeout;

use crate::api::{Change, Entry, Search, VIEW};

/// Changed records in one answer. One command can have many thousands.
const CHANGES: i64 = 100;

const WITHIN: Duration = Duration::from_secs(5);

/// The last time that PostgreSQL and the programs that show it agree on: the end of the year 9999.
const LAST_MICROSECOND: i64 = 253_402_300_799_999_999;

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    /// In microseconds since 1970.
    ended_at: i64,
    command: String,
    caller: String,
    staff_id: Option<i64>,
    result: String,
    missing: Option<String>,
    changes: i64,
    kinds: Vec<String>,
    records: Vec<i64>,
    actions: Vec<String>,
}

/// Finds entries of the audit record, newest first. The caller needs [`VIEW`]. For the next page, set
/// [`before`](Search::before) to the ID of the last entry.
pub async fn entries(
    database: &Database,
    caller: &Caller,
    search: &Search,
) -> Result<Vec<Entry>, CommandError> {
    database.check(caller, &VIEW).await?;
    let mut problems = Problems::default();
    let valid = (1..=100).contains(&search.limit);
    problems.check(valid, "limit", "invalid", "Enter 1 to 100");
    problems.into_result()?;
    find_entries(database, search).await
}

/// Without the checks of [`entries`].
pub(crate) async fn find_entries(
    database: &Database,
    search: &Search,
) -> Result<Vec<Entry>, CommandError> {
    within(async {
        let mut sql = query(search);
        let rows: Vec<Row> = sql.build_query_as().fetch_all(database.read()).await?;
        // Only staff, apps and agents have a name.
        let callers = rows.iter().filter_map(|row| Caller::id_in(&row.caller));
        let mut ids: Vec<_> = callers
            .chain(rows.iter().filter_map(|row| row.staff_id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let names = database.caller_names(&ids).await?;
        Ok(rows.into_iter().map(|row| entry(row, &names)).collect())
    })
    .await
}

/// The changed records of one entry, in the order in which the command named them. It skips `skip` of them and gives
/// the next 100 at most. The caller needs [`VIEW`].
pub async fn changes_of(
    database: &Database,
    caller: &Caller,
    entry: i64,
    skip: i64,
) -> Result<Vec<Change>, CommandError> {
    database.check(caller, &VIEW).await?;
    find_changes(database, entry, skip, CHANGES).await
}

/// Without the check of [`changes_of`].
pub(crate) async fn find_changes(
    database: &Database,
    entry: i64,
    skip: i64,
    limit: i64,
) -> Result<Vec<Change>, CommandError> {
    within(async {
        let rows: Vec<(String, i64, String)> = sqlx::query_as(
            "SELECT kind, record_id, action FROM audit.entry_change
             WHERE entry_id = $1 AND position > $2 ORDER BY position LIMIT $3",
        )
        .bind(entry)
        .bind(skip)
        .bind(limit)
        .fetch_all(database.read())
        .await?;
        Ok(rows.into_iter().map(change).collect())
    })
    .await
}

async fn within<T>(work: impl Future<Output = Result<T, CommandError>>) -> Result<T, CommandError> {
    let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
    timeout(WITHIN, work).await.map_err(too_late)?
}

/// Contains only the filters that are set, so PostgreSQL can choose the right index.
fn query(search: &Search) -> QueryBuilder<Postgres> {
    let mut sql = QueryBuilder::new("WITH page AS (SELECT * FROM audit.entry a WHERE true");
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
        sql.push(" AND a.id IN (SELECT entry_id FROM audit.entry_change WHERE kind = ")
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
        sql.push(" AND (a.ended_at, a.id) < (SELECT ended_at, id FROM audit.entry WHERE id = ")
            .push_bind(before)
            .push(")");
    }
    sql.push(" ORDER BY a.ended_at DESC, a.id DESC LIMIT ")
        .push_bind(i64::from(search.limit))
        .push(
            ") SELECT p.id, (extract(epoch FROM p.ended_at) * 1000000)::bigint AS ended_at, p.command,
                 p.caller, p.staff_id, p.result, p.missing, p.changes,
                 d.kinds, d.records, d.actions
             FROM page p
             CROSS JOIN LATERAL (
                 SELECT coalesce(array_agg(kind ORDER BY position), '{}') AS kinds,
                     coalesce(array_agg(record_id ORDER BY position), '{}') AS records,
                     coalesce(array_agg(action ORDER BY position), '{}') AS actions
                 FROM audit.entry_change WHERE entry_id = p.id AND position <= ",
        )
        .push_bind(CHANGES)
        .push(") d ORDER BY p.ended_at DESC, p.id DESC");
    sql
}

fn microseconds(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_micros()).map_or(LAST_MICROSECOND, |n| n.min(LAST_MICROSECOND))
}

fn entry(row: Row, names: &HashMap<i64, String>) -> Entry {
    let changes = row.kinds.into_iter().zip(row.records).zip(row.actions);
    let name = |id: Option<i64>| names.get(&id?).cloned();
    Entry {
        id: row.id,
        ended_at: UNIX_EPOCH + Duration::from_micros(row.ended_at.unsigned_abs()),
        caller_name: name(Caller::id_in(&row.caller)),
        command: row.command,
        caller: row.caller,
        staff: row.staff_id,
        staff_name: name(row.staff_id),
        result: row.result,
        missing: row.missing,
        changes: changes
            .map(|((kind, record), action)| change((kind, record, action)))
            .collect(),
        change_count: row.changes,
    }
}

fn change((kind, record_id, action): (String, i64, String)) -> Change {
    Change {
        kind,
        record_id,
        action,
    }
}
