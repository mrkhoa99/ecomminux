//! The command `audit` at the command line.

use std::time::SystemTime;

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::operator::{Given, OperatorCommand, OperatorOption};

use crate::api::{Entry, Search, entries};

const OPERATOR: Caller = Caller::system("audit");

pub(crate) fn command() -> OperatorCommand {
    let about = "Set up storage, then show who did what, newest first";
    OperatorCommand::new("audit", about, show)
        .option(OperatorOption::new(
            "caller",
            "Who ran the command, such as \"agent 12\"",
        ))
        .option(
            OperatorOption::new(
                "staff",
                "The ID of a staff member. Also shows what their agents did",
            )
            .checked(|text| number(text).map(drop)),
        )
        .option(OperatorOption::new(
            "command",
            "The name of a command, such as catalog.rename_product",
        ))
        .option(
            OperatorOption::new("record", "A changed record, such as catalog.product:12")
                .checked(|text| record(text).map(drop)),
        )
        .option(OperatorOption::new(
            "result",
            "\"saved\", \"repeated\" or a kind of error, such as not_allowed",
        ))
        .option(
            OperatorOption::new(
                "since",
                "From this time in UTC, such as 2026-12-20 or 2026-12-20T14:05:00Z",
            )
            .checked(|text| time(text).map(drop)),
        )
        .option(
            OperatorOption::new("until", "Before this time in UTC")
                .checked(|text| time(text).map(drop)),
        )
        .option(
            OperatorOption::new("before", "Continue after the entry with this ID")
                .checked(|text| number(text).map(drop)),
        )
        .option(
            OperatorOption::new("limit", "How many entries to show, 1 to 100")
                .default("50")
                .checked(|text| count(text).map(drop)),
        )
}

async fn show(database: Database, given: Given) -> Result<String, CommandError> {
    let text = |option| given.get(option).map(str::to_owned);
    let default = Search::default();
    let search = Search {
        caller: text("caller"),
        staff: given.read("staff", number)?,
        command: text("command"),
        record: given.read("record", record)?,
        result: text("result"),
        since: given.read("since", time)?,
        until: given.read("until", time)?,
        before: given.read("before", number)?,
        limit: given.read("limit", count)?.unwrap_or(default.limit),
    };
    let found = entries(&database, &OPERATOR, &search).await?;
    Ok(found.iter().map(|entry| line(entry) + "\n").collect())
}

fn number(text: &str) -> Result<i64, &'static str> {
    text.parse().map_err(|_| "expected a number")
}

fn count(text: &str) -> Result<u32, &'static str> {
    text.parse().map_err(|_| "expected a number")
}

pub(crate) fn record(text: &str) -> Result<(String, i64), &'static str> {
    let expected = "expected a kind and an ID, such as catalog.product:12";
    let (kind, id) = text.rsplit_once(':').ok_or(expected)?;
    Ok((kind.to_owned(), id.parse().map_err(|_| expected)?))
}

fn time(text: &str) -> Result<SystemTime, &'static str> {
    let start_of_day = format!("{text}T00:00:00Z");
    humantime::parse_rfc3339(text)
        .or_else(|_| humantime::parse_rfc3339(&start_of_day))
        .map_err(|_| "expected a date such as 2026-12-20 or 2026-12-20T14:05:00Z")
}

/// One line for a person or a script. The parts have two spaces between them.
fn line(entry: &Entry) -> String {
    let time = humantime::format_rfc3339_seconds(entry.ended_at);
    let mut who = with_name(entry.caller.clone(), entry.caller_name.as_deref());
    if let Some(staff) = entry.staff {
        let staff = format!("staff {staff}");
        if staff != entry.caller {
            who += " for ";
            who += &with_name(staff, entry.staff_name.as_deref());
        }
    }
    let mut parts = vec![
        entry.id.to_string(),
        time.to_string(),
        who,
        entry.command.clone(),
        entry.result.clone(),
    ];
    parts.extend(entry.missing.as_ref().map(|name| format!("needs {name}")));
    if !entry.changes.is_empty() {
        let mut changes: Vec<_> = entry
            .changes
            .iter()
            .map(|change| format!("{}:{} {}", change.kind, change.record_id, change.action))
            .collect();
        let others = entry.change_count - i64::try_from(changes.len()).unwrap_or(i64::MAX);
        if others > 0 {
            changes.push(format!("and {others} more"));
        }
        parts.push(changes.join(", "));
    }
    // A visitor can choose its ID. It must not start a new line or control the terminal.
    parts.join("  ").replace(char::is_control, "?")
}

fn with_name(caller: String, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{caller} ({name})"),
        None => caller,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use crate::api::Change;

    use super::*;

    fn entry() -> Entry {
        Entry {
            id: 8123,
            ended_at: UNIX_EPOCH + Duration::from_secs(1_797_948_309),
            command: "catalog.rename_product".into(),
            caller: "agent 12".into(),
            caller_name: Some("Text helper".into()),
            staff: Some(3),
            staff_name: Some("Anna".into()),
            result: "saved".into(),
            missing: None,
            changes: vec![Change {
                kind: "catalog.product".into(),
                record_id: 12,
                action: "renamed".into(),
            }],
            change_count: 1,
        }
    }

    #[test]
    fn a_line_has_every_part() {
        assert_eq!(
            line(&entry()),
            "8123  2026-12-22T14:05:09Z  agent 12 (Text helper) for staff 3 (Anna)  \
             catalog.rename_product  saved  catalog.product:12 renamed"
        );
        let many = Entry {
            change_count: 250,
            ..entry()
        };
        assert!(line(&many).ends_with("renamed, and 249 more"));
    }

    #[test]
    fn a_refusal_names_the_permission_and_staff_are_named_once() {
        let refused = Entry {
            caller: "staff 3".into(),
            caller_name: Some("Anna".into()),
            result: "not_allowed".into(),
            missing: Some("orders.refund".into()),
            changes: vec![],
            change_count: 0,
            ..entry()
        };
        let line = line(&refused);
        assert!(line.contains("Z  staff 3 (Anna)  catalog."), "{line}");
        assert!(line.ends_with("not_allowed  needs orders.refund"), "{line}");
    }

    #[test]
    fn a_visitor_cannot_add_a_line() {
        let visitor = Entry {
            caller: "visitor 1\n9999  \u{1b}[2J".into(),
            ..entry()
        };
        assert!(!line(&visitor).contains(char::is_control));
    }
}
