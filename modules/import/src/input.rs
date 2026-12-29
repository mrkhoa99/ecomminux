//! What several commands get, and its checks.

use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{CommandError, Problems, Tx};
use sqlx::types::Json;

const LONGEST_ADDRESS: usize = 2000;

/// So that an address that was moved to another table cannot be read.
const PURPOSE: &str = "import.address";

/// Such as `{"source": "erp"}`.
pub(crate) type Fields = BTreeMap<String, String>;

pub(crate) fn as_json(fields: &Fields) -> Json<&Fields> {
    Json(fields)
}

/// The machine in an address, such as `erp.example.com`. The worker checks the rest when it fetches the file.
pub(crate) fn machine(address: &str) -> Option<&str> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let machine = rest.split(['/', '?', '#']).next()?;
    let is_plain = |c: char| !c.is_whitespace() && !c.is_control() && c != '@' && c != '\\';
    (!machine.is_empty() && machine.chars().all(is_plain)).then_some(machine)
}

pub(crate) fn check_address(address: &str, problems: &mut Problems) {
    let message = "Enter an address that starts with http:// or https://, without a user name";
    let valid = address.len() <= LONGEST_ADDRESS && machine(address).is_some();
    problems.check(valid, "address", "invalid", message);
}

pub(crate) fn encrypt(tx: &Tx, address: &str) -> Result<Vec<u8>, CommandError> {
    tx.encryption().encrypt(PURPOSE, address)
}

pub(crate) fn decrypt(
    database: &ecomminux_kernel::command::Database,
    address: &[u8],
) -> Result<String, CommandError> {
    database.encryption().decrypt(PURPOSE, address)
}

/// Is there such a load, does it have these fields, and may the caller do it?
pub(crate) async fn check_load(
    tx: &mut Tx,
    load: &str,
    fields: &Fields,
) -> Result<(), CommandError> {
    let mut problems = Problems::default();
    let Some(kind) = tx.loads().iter().find(|kind| kind.name() == load).cloned() else {
        problems.add("load", "unknown", "There is no such load in this shop");
        return Err(CommandError::Invalid(problems));
    };
    for field in kind.fields() {
        let is_there = fields.contains_key(*field);
        let message = format!("This load needs the field \"{field}\"");
        problems.check(is_there, &format!("fields.{field}"), "missing", &message);
    }
    for field in fields.keys() {
        let is_known = kind.fields().contains(&field.as_str());
        let message = "This load has no such field";
        problems.check(is_known, &format!("fields.{field}"), "unknown", message);
    }
    problems.into_result()?;
    if let Err(error) = kind.check_fields(fields) {
        let CommandError::Invalid(found) = error else {
            return Err(error);
        };
        let mut named = Problems::default();
        for problem in found.iter() {
            let field = format!("fields.{}", problem.field);
            named.add(field, problem.code, problem.message.clone());
        }
        return Err(CommandError::Invalid(named));
    }
    match kind.access() {
        Access::Needs(permission) => tx.check_permission(permission).await,
        Access::Public => Ok(()),
    }
}

/// The caller, for the time after this command.
pub(crate) fn caller_for_later(tx: &Tx) -> Result<String, CommandError> {
    let caller = tx.caller().for_later();
    caller.ok_or(CommandError::Conflict(
        "only staff, an app or an agent can start an import",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_machine_is_shown() {
        for (address, expected) in [
            (
                "https://erp.example.com/a?key=secret",
                Some("erp.example.com"),
            ),
            ("http://10.0.0.1:8080", Some("10.0.0.1:8080")),
            (
                "https://erp.example.com?key=secret",
                Some("erp.example.com"),
            ),
            ("https://erp.example.com#secret", Some("erp.example.com")),
            ("https://anna:secret@erp.example.com/a", None),
            ("https://secret\\erp.example.com/a", None),
            ("ftp://erp.example.com/a", None),
            ("https:///a", None),
            ("erp.example.com", None),
        ] {
            assert_eq!(machine(address), expected, "{address}");
        }
    }
}
