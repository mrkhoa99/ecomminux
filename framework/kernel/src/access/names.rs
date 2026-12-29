use std::collections::HashMap;

use crate::command::{CommandError, Database};

impl Database {
    /// The names of staff, apps and agents by their [IDs](super::Caller::id), also of those that are switched off. An
    /// unknown ID is left out. It checks no permission, so the module that shows the names must do that.
    pub async fn caller_names(&self, ids: &[i64]) -> Result<HashMap<i64, String>, CommandError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let names: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, name FROM kernel.caller WHERE id = ANY($1)")
                .bind(ids)
                .fetch_all(self.read())
                .await?;
        Ok(names.into_iter().collect())
    }
}
