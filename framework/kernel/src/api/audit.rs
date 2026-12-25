//! The audit record over HTTP.

use serde::{Deserialize, Serialize};

use super::{Endpoint, Page, PageRequest, Read, Time};
use crate::access::Access;
use crate::audit::{AuditChange, AuditEntry, AuditSearch, READ_AUDIT};
use crate::command::{CommandError, Problems};

pub(crate) fn kernel_endpoints() -> Vec<Endpoint> {
    let access = Access::Needs(&READ_AUDIT);
    vec![
        Endpoint::list("/audit", access, entries),
        Endpoint::list("/audit/{entry}/changes", access, changes),
    ]
}

/// The same filters as in [`AuditSearch`].
#[derive(Deserialize)]
struct Search {
    caller: Option<String>,
    staff: Option<i64>,
    command: Option<String>,
    /// Such as `catalog.product:12`.
    record: Option<String>,
    result: Option<String>,
    since: Option<Time>,
    until: Option<Time>,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    ended_at: Time,
    command: String,
    caller: String,
    caller_name: Option<String>,
    staff: Option<i64>,
    staff_name: Option<String>,
    result: String,
    missing: Option<String>,
    changes: Vec<Change>,
    change_count: i64,
}

#[derive(Serialize)]
struct Change {
    kind: String,
    record_id: i64,
    action: String,
}

async fn entries(read: Read<Search>, page: PageRequest) -> Result<Page<Entry>, CommandError> {
    let input = read.input;
    let record = input.record.map(|text| {
        let (kind, id) = text.rsplit_once(':')?;
        Some((kind.to_owned(), id.parse().ok()?))
    });
    let mut problems = Problems::default();
    let message = "Enter a kind and an ID, such as catalog.product:12";
    problems.check(record != Some(None), "record", "invalid", message);
    problems.into_result()?;
    let search = AuditSearch {
        caller: input.caller,
        staff: input.staff,
        command: input.command,
        record: record.flatten(),
        result: input.result,
        since: input.since.map(|time| time.0),
        until: input.until.map(|time| time.0),
        before: page.after()?,
        limit: page.limit() + 1,
    };
    let entries = read.database.find_audit(&search).await?;
    let entries = entries.into_iter().map(entry).collect();
    Ok(Page::new(entries, &page, |entry: &Entry| entry.id))
}

#[derive(Deserialize)]
struct Changes {
    entry: i64,
}

async fn changes(read: Read<Changes>, page: PageRequest) -> Result<Page<Change>, CommandError> {
    let entry = read.input.entry;
    let skip = page.after()?.unwrap_or(0);
    let limit = i64::from(page.limit());
    let changes = read
        .database
        .find_changes(entry, skip, page.one_more())
        .await?;
    let changes = changes.into_iter().map(change).collect();
    // Changes have no ID, so the place is their number.
    Ok(Page::new(changes, &page, |_| skip.saturating_add(limit)))
}

fn entry(entry: AuditEntry) -> Entry {
    Entry {
        id: entry.id,
        ended_at: Time(entry.ended_at),
        command: entry.command,
        caller: entry.caller,
        caller_name: entry.caller_name,
        staff: entry.staff,
        staff_name: entry.staff_name,
        result: entry.result,
        missing: entry.missing,
        changes: entry.changes.into_iter().map(change).collect(),
        change_count: entry.change_count,
    }
}

fn change(change: AuditChange) -> Change {
    Change {
        kind: change.kind,
        record_id: change.record_id,
        action: change.action,
    }
}
