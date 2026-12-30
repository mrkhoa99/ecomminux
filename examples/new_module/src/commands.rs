//! What can be changed.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, ITEM};

/// Adds an item, and returns its ID.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddItem {
    pub name: String,
}

impl Command for AddItem {
    const NAME: &'static str = "new_module.add_item";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        let valid = !self.name.trim().is_empty();
        problems.check(valid, "name", "required", "Enter a name");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO new_module.item (name) VALUES ($1) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(self.name.trim())
            .fetch_one(tx.db())
            .await?;
        // Other modules, indexes and the cache follow these entries.
        tx.record(ITEM, id, "created");
        Ok(id)
    }
}
