use std::collections::BTreeMap;

use catalog::api::{markets, variants_by_sku};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Load, LoadResult, Loaded};
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use ecomminux_kernel::money::UnitPrice;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::api::{EDIT, VARIANT};
use crate::check::Found;
use crate::store;

/// Sets the prices of one variant, from a line of a file. Markets that it does not name stay as they are.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct LoadBasePrices {
    pub sku: String,
    /// By the code of the market. `None` removes the price.
    pub prices: BTreeMap<String, Option<UnitPrice>>,
}

impl Command for LoadBasePrices {
    const NAME: &'static str = "pricing.load_base_prices";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Loaded;

    async fn run(&self, tx: &mut Tx) -> Result<Loaded, CommandError> {
        let mut found = Found::default();
        let ids = variants_by_sku(tx.db(), &[&self.sku]).await?;
        let id = ids.first().copied().flatten();
        if id.is_none() {
            found.add("sku", "unknown", "No variant has this SKU");
        }
        let all = markets(tx.db()).await?;
        let mut wanted = Vec::new();
        for (code, price) in &self.prices {
            let field = format!("prices.{code}");
            let Some(market) = all.iter().find(|market| market.code == *code) else {
                found.add(field, "unknown", "No market has this code");
                continue;
            };
            if let Some(price) = price {
                found.price(field, *price, market.currency);
            }
            wanted.push((market.id, *price));
        }
        found.into_problems().into_result()?;
        let id = id.ok_or_else(|| CommandError::internal("a variant is missing"))?;

        let places: Vec<_> = wanted.iter().map(|(market, _)| (id, *market)).collect();
        let before = store::lock(tx.db(), &places).await?;
        let mut changes = Vec::new();
        for (place, (_, price)) in places.iter().zip(wanted) {
            if before.get(place).map(|old| old.price) != price {
                changes.push((*place, price));
            }
        }
        if changes.is_empty() {
            tx.nothing_to_record();
            let result = LoadResult::Unchanged;
            return Ok(Loaded { result, id });
        }
        // If somebody else was faster, the next attempt sees their price.
        let saved = store::save(tx.db(), &before, &changes).await?;
        saved.ok_or(CommandError::Temporary(Temporary::Busy))?;
        tx.record(VARIANT, id, "base_price_changed");
        let result = match before.is_empty() {
            true => LoadResult::Added,
            false => LoadResult::Changed,
        };
        Ok(Loaded { result, id })
    }
}

impl Load for LoadBasePrices {
    const KEY_FIELD: &'static str = "sku";

    fn key(&self) -> &str {
        &self.sku
    }

    fn marks(&self) -> Vec<String> {
        vec![self.sku.trim().to_lowercase()]
    }

    /// Compares the lines with the saved prices. A line with a mistake is never the same as those.
    async fn unchanged(
        database: &Database,
        lines: &[Self],
    ) -> Result<Vec<Option<i64>>, CommandError> {
        let skus: Vec<_> = lines.iter().map(|line| line.sku.as_str()).collect();
        let ids = variants_by_sku(database.read(), &skus).await?;
        let all = markets(database.read()).await?;
        let known: Vec<_> = ids.iter().flatten().copied().collect();
        let saved = store::find(database.read(), &known).await?;
        let is_same = |id: i64, line: &Self| {
            line.prices.iter().all(|(code, price)| {
                let market = all.iter().find(|market| market.code == *code);
                market.is_some_and(|market| {
                    saved.get(&(id, market.id)).map(|old| old.price) == *price
                })
            })
        };
        let lines = ids.into_iter().zip(lines);
        Ok(lines
            .map(|(id, line)| id.filter(|id| is_same(*id, line)))
            .collect())
    }
}
