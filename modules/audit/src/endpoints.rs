//! The audit record over HTTP.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Problems};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{self, VIEW};
use crate::operator::record;
use crate::read::{find_changes, find_entries};

pub(crate) fn endpoints() -> Vec<Endpoint> {
    let access = Access::Needs(&VIEW);
    vec![
        Endpoint::list(
            "/entries",
            "Finds out who did what and when in the audit record, the newest first",
            access,
            entries,
        ),
        Endpoint::list(
            "/entries/{entry}/changes",
            "Lists everything that one entry of the audit record has changed",
            access,
            changes,
        ),
    ]
}

/// The same filters as in [`api::Search`]. There are exact times here, and not days.
#[derive(Deserialize, JsonSchema)]
struct Search {
    /// Who did it: a kind and an ID, such as `staff:3`.
    caller: Option<String>,
    /// The ID of a staff member. It also finds what their agents did.
    staff: Option<i64>,
    /// The name of a change, such as `catalog.edit_product`.
    command: Option<String>,
    /// Such as `catalog.product:12`.
    record: Option<String>,
    /// `saved`, or why it was refused, such as `not_allowed`.
    result: Option<String>,
    /// From this moment on.
    from_time: Option<Time>,
    /// Before this moment.
    until_time: Option<Time>,
}

#[derive(Serialize, JsonSchema)]
struct Entry {
    id: i64,
    ended_at: Time,
    command: String,
    caller: String,
    #[schemars(extend("x-personal" = true))]
    caller_name: Option<String>,
    staff: Option<i64>,
    #[schemars(extend("x-personal" = true))]
    staff_name: Option<String>,
    result: String,
    missing: Option<String>,
    changes: Vec<Change>,
    change_count: i64,
}

#[derive(Serialize, JsonSchema)]
struct Change {
    kind: String,
    record_id: i64,
    action: String,
}

async fn entries(read: Read<Search>, page: PageRequest) -> Result<Page<Entry>, CommandError> {
    let input = read.input;
    let record = input.record.as_deref().map(record).transpose();
    let record = record.map_err(|_| {
        let mut problems = Problems::default();
        let message = "Enter a kind and an ID, such as catalog.product:12";
        problems.add("record", "invalid", message);
        CommandError::Invalid(problems)
    })?;
    let search = api::Search {
        caller: input.caller,
        staff: input.staff,
        command: input.command,
        record,
        result: input.result,
        since: input.from_time.map(|time| time.0),
        until: input.until_time.map(|time| time.0),
        before: page.after()?,
        limit: page.limit() + 1,
    };
    let entries = find_entries(&read.database, &search).await?;
    let entries = entries.into_iter().map(entry).collect();
    Ok(Page::new(entries, &page, |entry: &Entry| entry.id))
}

#[derive(Deserialize, JsonSchema)]
struct Changes {
    entry: i64,
}

async fn changes(read: Read<Changes>, page: PageRequest) -> Result<Page<Change>, CommandError> {
    let entry = read.input.entry;
    let skip = page.after()?.unwrap_or(0);
    let limit = i64::from(page.limit());
    let changes = find_changes(&read.database, entry, skip, page.one_more()).await?;
    let changes = changes.into_iter().map(change).collect();
    // Changes have no ID, so the place is their number.
    Ok(Page::new(changes, &page, |_| skip.saturating_add(limit)))
}

fn entry(entry: api::Entry) -> Entry {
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

fn change(change: api::Change) -> Change {
    Change {
        kind: change.kind,
        record_id: change.record_id,
        action: change.action,
    }
}
