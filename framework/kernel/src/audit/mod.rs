//! The audit record: who ran each command, for whom, and the result. Commands do nothing for it.
//! [`Database::execute`](crate::command::Database::execute) writes the entries.

mod keep;
mod read;
mod write;

use std::time::SystemTime;

use crate::access::Permission;

pub use keep::KEEP_AUDIT;
pub(crate) use write::save_failure;

/// Read the audit record.
pub const READ_AUDIT: Permission = Permission::new(
    "kernel.read_audit",
    "See who did what, and what was refused",
);

/// Which entries to read. All filters that are set must match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditSearch {
    /// The caller as text, such as `agent 12`.
    pub caller: Option<String>,
    /// The ID of a staff member. Also finds what their agents did.
    pub staff: Option<i64>,
    /// Such as `catalog.rename_product`.
    pub command: Option<String>,
    /// The kind and ID of a changed record, such as `catalog.product` and 12.
    pub record: Option<(String, i64)>,
    /// `saved`, `repeated`, or the [kind of an error](crate::command::CommandError::kind).
    pub result: Option<String>,
    /// From this time.
    pub since: Option<SystemTime>,
    /// Before this time.
    pub until: Option<SystemTime>,
    /// The ID of the last entry of the page before.
    pub before: Option<i64>,
    /// 1 to 100.
    pub limit: u32,
}

impl Default for AuditSearch {
    fn default() -> Self {
        Self {
            caller: None,
            staff: None,
            command: None,
            record: None,
            result: None,
            since: None,
            until: None,
            before: None,
            limit: 50,
        }
    }
}

/// What one command did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: i64,
    pub ended_at: SystemTime,
    pub command: String,
    /// Such as `agent 12`.
    pub caller: String,
    /// The system and visitors have no name.
    pub caller_name: Option<String>,
    /// The staff member who ran the command, or the one that the agent works for.
    pub staff: Option<i64>,
    pub staff_name: Option<String>,
    /// `saved`, `repeated`, or the [kind of an error](crate::command::CommandError::kind).
    pub result: String,
    /// The permission that was missing, or `owner` when only an owner may do it.
    pub missing: Option<String>,
    /// The first 100 changed records. [`audit_changes`](crate::command::Database::audit_changes)
    /// gives the others.
    pub changes: Vec<AuditChange>,
    /// The number of all changed records.
    pub change_count: i64,
}

/// A record that a command changed, such as `catalog.product`, 12, `renamed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditChange {
    pub kind: String,
    pub record_id: i64,
    pub action: String,
}
