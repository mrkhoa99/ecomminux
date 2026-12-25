//! How `audit` shows an entry.

use ecomminux_kernel::audit::AuditEntry;

/// One line for a person or a script. The parts have two spaces between them.
pub(crate) fn line(entry: &AuditEntry) -> String {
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

    use ecomminux_kernel::audit::AuditChange;

    use super::*;

    fn entry() -> AuditEntry {
        AuditEntry {
            id: 8123,
            ended_at: UNIX_EPOCH + Duration::from_secs(1_797_948_309),
            command: "catalog.rename_product".into(),
            caller: "agent 12".into(),
            caller_name: Some("Text helper".into()),
            staff: Some(3),
            staff_name: Some("Anna".into()),
            result: "saved".into(),
            missing: None,
            changes: vec![AuditChange {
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
        let many = AuditEntry {
            change_count: 250,
            ..entry()
        };
        assert!(line(&many).ends_with("renamed, and 249 more"));
    }

    #[test]
    fn a_refusal_names_the_permission_and_staff_are_named_once() {
        let refused = AuditEntry {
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
        let visitor = AuditEntry {
            caller: "visitor 1\n9999  \u{1b}[2J".into(),
            ..entry()
        };
        assert!(!line(&visitor).contains(char::is_control));
    }
}
