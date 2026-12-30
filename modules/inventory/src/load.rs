use std::collections::{BTreeMap, HashMap};

use catalog::api::variants_by_sku;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Load, LoadResult, Loaded};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::api::EDIT;
use crate::check::Found;
use crate::levels::{Why, save};
use crate::store::{self, Place};

/// Sets the levels of one variant, from a line of a file. Locations that it does not name stay as they are.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct LoadStock {
    pub sku: String,
    /// By the code of the location.
    pub levels: BTreeMap<String, i32>,
}

impl Command for LoadStock {
    const NAME: &'static str = "inventory.load_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Loaded;

    async fn run(&self, tx: &mut Tx) -> Result<Loaded, CommandError> {
        let mut found = Found::default();
        let ids = variants_by_sku(tx.db(), &[&self.sku]).await?;
        let id = ids.first().copied().flatten();
        if id.is_none() {
            found.add("sku", "unknown", "No variant has this SKU");
        }
        let all = store::all_locations(tx.db()).await?;
        let mut wanted = Vec::new();
        for (code, quantity) in &self.levels {
            let field = format!("levels.{code}");
            let Some(location) = all.iter().find(|location| location.code == *code) else {
                found.add(field, "unknown", "No location has this code");
                continue;
            };
            found.quantity(field, *quantity);
            wanted.push((location.id, i64::from(*quantity)));
        }
        found.into_problems().into_result()?;
        let id = id.ok_or_else(|| CommandError::internal("a variant is missing"))?;

        let is_known = !store::of_variants(tx.db(), &[id]).await?.is_empty();
        let places: Vec<Place> = wanted.iter().map(|(location, _)| (id, *location)).collect();
        let before = store::lock(tx.db(), &places).await?;
        let mut changes = Vec::new();
        for (place, (_, quantity)) in places.iter().zip(wanted) {
            let old = before.get(place).copied().unwrap_or_default();
            if old.is_new() || old.quantity != quantity {
                changes.push(old.to(*place, quantity));
            }
        }
        let why = Why {
            reason: "loaded",
            ..Why::default()
        };
        save(tx, &changes, why).await?;
        let result = match (changes.is_empty(), is_known) {
            (true, _) => LoadResult::Unchanged,
            (false, true) => LoadResult::Changed,
            (false, false) => LoadResult::Added,
        };
        Ok(Loaded { result, id })
    }
}

impl Load for LoadStock {
    const KEY_FIELD: &'static str = "sku";

    fn key(&self) -> &str {
        &self.sku
    }

    fn marks(&self) -> Vec<String> {
        vec![self.sku.trim().to_lowercase()]
    }

    /// Compares the lines with the saved levels. A line with a mistake is never the same as those.
    async fn unchanged(
        database: &Database,
        lines: &[Self],
    ) -> Result<Vec<Option<i64>>, CommandError> {
        let skus: Vec<_> = lines.iter().map(|line| line.sku.as_str()).collect();
        let ids = variants_by_sku(database.read(), &skus).await?;
        let all = store::all_locations(database.read()).await?;
        let known: Vec<_> = ids.iter().flatten().copied().collect();
        let saved = store::of_variants(database.read(), &known)
            .await?
            .into_iter();
        let saved: HashMap<Place, i64> = saved
            .map(|level| ((level.variant, level.location), level.quantity))
            .collect();
        let is_same = |id: i64, line: &Self| {
            line.levels.iter().all(|(code, quantity)| {
                let location = all.iter().find(|location| location.code == *code);
                let saved = location.and_then(|location| saved.get(&(id, location.id)));
                saved == Some(&i64::from(*quantity))
            })
        };
        let lines = ids.into_iter().zip(lines);
        Ok(lines
            .map(|(id, line)| id.filter(|id| is_same(*id, line)))
            .collect())
    }
}
