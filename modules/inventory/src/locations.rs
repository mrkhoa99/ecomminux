//! Changes of locations.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{LOCATION, MANAGE_LOCATIONS};
use crate::check::Found;
use crate::store;

/// Adds a place with goods, such as a warehouse or a store.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddLocation {
    /// Small letters, digits and `_`. Files use it, so it never changes.
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditLocation {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedLocation {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

impl Command for AddLocation {
    const NAME: &'static str = "inventory.add_location";
    const ACCESS: Access = Access::Needs(&MANAGE_LOCATIONS);
    type Output = SavedLocation;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLocation, CommandError> {
        let mut found = Found::default();
        found.code(&self.code);
        let name = found.name(&self.name);
        found.into_problems().into_result()?;
        let saved = store::add_location(tx.db(), &self.code, name).await?;
        let Some((id, version)) = saved else {
            let mut found = Found::default();
            found.add("code", "taken", "Another location has this code");
            return Err(CommandError::Invalid(found.into_problems()));
        };
        tx.record(LOCATION, id, "created");
        Ok(SavedLocation { id, version })
    }
}

impl Command for EditLocation {
    const NAME: &'static str = "inventory.edit_location";
    const ACCESS: Access = Access::Needs(&MANAGE_LOCATIONS);
    type Output = SavedLocation;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLocation, CommandError> {
        let old = store::lock_location(tx.db(), self.id).await?;
        let old = old.ok_or(CommandError::NotFound("location"))?;
        let version = self.version.check(old.version)?;
        let mut found = Found::default();
        let name = found.name(&self.name);
        found.into_problems().into_result()?;
        let id = old.id;
        if name == old.name {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedLocation { id, version });
        }
        store::rename_location(tx.db(), id, version, name).await?;
        tx.record(LOCATION, id, "edited");
        Ok(SavedLocation { id, version })
    }
}
