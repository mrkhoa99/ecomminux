//! Groups of customers, such as wholesale.

use std::collections::HashMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{ACCOUNT, EDIT, GENERAL, GROUP};
use crate::store;

const MOST_CUSTOMERS: usize = 1000;
const LONGEST_CODE: usize = 40;
const LONGEST_NAME: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddGroup {
    /// 1 to 40 lowercase letters, digits or underscores, starting with a letter. It never changes.
    pub code: String,
    /// For staff. Customers do not see it.
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditGroup {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
}

/// Only for a group without customers, and never for [`GENERAL`].
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeleteGroup {
    pub id: i64,
    pub version: Version,
}

/// Puts customers in a group, and takes them out of the one before. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetGroup {
    pub group: i64,
    /// 1 to 1,000.
    pub customers: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedGroup {
    pub id: i64,
    /// Send it with the next change.
    pub version: Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedCustomers {
    /// How many are not as before.
    pub changed: u32,
}

fn is_code(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.len() <= LONGEST_CODE
        && text.chars().all(is_allowed)
}

fn read_name(name: &str, problems: &mut Problems) -> String {
    let name = name.trim();
    let is_short = (1..=LONGEST_NAME).contains(&name.chars().count());
    let valid = is_short && !name.contains(char::is_control);
    problems.check(valid, "name", "invalid", "Enter 1 to 100 characters");
    name.to_owned()
}

fn wrong(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

impl Command for AddGroup {
    const NAME: &'static str = "customer.add_group";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedGroup;

    async fn run(&self, tx: &mut Tx) -> Result<SavedGroup, CommandError> {
        let mut problems = Problems::default();
        let message =
            "Enter 1 to 40 lowercase letters, digits or underscores, starting with a letter";
        problems.check(is_code(&self.code), "code", "invalid", message);
        let name = read_name(&self.name, &mut problems);
        problems.into_result()?;
        let added = store::add_group(tx.db(), &self.code, &name).await?;
        let taken = || wrong("code", "taken", "There is a group with this code");
        let id = added.ok_or_else(taken)?;
        tx.record(GROUP, id, "created");
        let version = Version::new(1);
        Ok(SavedGroup { id, version })
    }
}

impl Command for EditGroup {
    const NAME: &'static str = "customer.edit_group";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedGroup;

    async fn run(&self, tx: &mut Tx) -> Result<SavedGroup, CommandError> {
        let id = self.id;
        let (current, old) = store::lock_group(tx.db(), id).await?;
        let version = self.version.check(current)?;
        let mut problems = Problems::default();
        let name = read_name(&self.name, &mut problems);
        problems.into_result()?;
        if name == old {
            tx.nothing_to_record();
            return Ok(SavedGroup {
                id,
                version: current,
            });
        }
        store::save_group(tx.db(), id, version, &name).await?;
        tx.record(GROUP, id, "edited");
        Ok(SavedGroup { id, version })
    }
}

impl Command for DeleteGroup {
    const NAME: &'static str = "customer.delete_group";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // After the lock, nobody can put a customer in it.
        let (current, _) = store::lock_group(tx.db(), self.id).await?;
        self.version.check(current)?;
        if self.id == GENERAL {
            let message = "new customers are in this group, so it cannot be deleted";
            return Err(CommandError::Conflict(message));
        }
        if store::has_customers(tx.db(), self.id).await? {
            let message = "there are customers in this group, so move them first";
            return Err(CommandError::Conflict(message));
        }
        store::delete_group(tx.db(), self.id).await?;
        tx.record(GROUP, self.id, "deleted");
        Ok(())
    }
}

impl Command for SetGroup {
    const NAME: &'static str = "customer.set_group";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedCustomers;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCustomers, CommandError> {
        if !(1..=MOST_CUSTOMERS).contains(&self.customers.len()) {
            return Err(wrong("customers", "invalid", "Send 1 to 1000 customers"));
        }
        if !store::keep_group(tx.db(), self.group).await? {
            return Err(wrong("group", "unknown", "This group does not exist"));
        }
        let old = store::lock_customers(tx.db(), &self.customers).await?;
        let old: HashMap<i64, i64> = old.into_iter().collect();
        if !self.customers.iter().all(|id| old.contains_key(id)) {
            let message = "One of these customers does not exist";
            return Err(wrong("customers", "unknown", message));
        }
        let is_changed = |(id, group): (i64, i64)| (group != self.group).then_some(id);
        let mut changed: Vec<_> = old.into_iter().filter_map(is_changed).collect();
        changed.sort_unstable();
        if changed.is_empty() {
            tx.nothing_to_record();
            return Ok(ChangedCustomers { changed: 0 });
        }
        store::set_group(tx.db(), self.group, &changed).await?;
        for customer in &changed {
            tx.record(ACCOUNT, *customer, "group_changed");
        }
        let changed = u32::try_from(changed.len()).unwrap_or(u32::MAX);
        Ok(ChangedCustomers { changed })
    }
}
