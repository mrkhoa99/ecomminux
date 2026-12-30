//! Changes of methods and weights.

use std::collections::HashSet;

use catalog::api::{delivery_kinds, markets, variants};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, METHOD, WEIGHT};
use crate::check::{MOST_GRAMS, Wanted, WeightPrice, is_code};
use crate::store;

pub(crate) const MOST_WEIGHTS: usize = 1000;

/// Adds a shipping method to a market.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddMethod {
    /// It never changes.
    pub market: i64,
    /// 1 to 40 lowercase letters, digits or underscores. It never changes, because orders will name it.
    pub code: String,
    /// For buyers.
    pub name: String,
    /// Without it, nobody gets it.
    pub active: Option<bool>,
    /// Without countries, it is for all of the market.
    pub countries: Option<Vec<String>>,
    /// Only for postcodes that begin like one of these.
    pub only_postcodes: Option<Vec<String>>,
    /// Not for postcodes that begin like one of these.
    pub not_postcodes: Option<Vec<String>>,
    /// If the shipped goods cost at least this, it is free.
    pub free_from: Option<Amount>,
    /// 1 to 50, from light to heavy.
    pub rates: Vec<WeightPrice>,
}

/// Replaces everything except the market and the code. What is missing is taken away. The fields are as in [`AddMethod`].
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditMethod {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
    pub active: Option<bool>,
    pub countries: Option<Vec<String>>,
    pub only_postcodes: Option<Vec<String>>,
    pub not_postcodes: Option<Vec<String>>,
    pub free_from: Option<Amount>,
    pub rates: Vec<WeightPrice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedMethod {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// Both commands have these fields, and a client sends them without another level.
macro_rules! wanted {
    ($command:expr) => {
        Wanted {
            name: $command.name.clone(),
            active: $command.active,
            countries: $command.countries.clone(),
            only_postcodes: $command.only_postcodes.clone(),
            not_postcodes: $command.not_postcodes.clone(),
            free_from: $command.free_from,
            rates: $command.rates.clone(),
        }
    };
}

impl Command for AddMethod {
    const NAME: &'static str = "shipping.add_method";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedMethod;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMethod, CommandError> {
        let mut problems = Problems::default();
        let all = markets(tx.db()).await?;
        let Some(market) = all.iter().find(|market| market.id == self.market) else {
            problems.add("market", "unknown", "This market does not exist");
            return Err(CommandError::Invalid(problems));
        };
        let message = "Enter 1 to 40 lowercase letters, digits or underscores";
        problems.check(is_code(&self.code), "code", "invalid", message);
        let terms = wanted!(self).check(market.currency, &market.countries, &mut problems);
        problems.into_result()?;
        let added = store::add(tx.db(), market.id, market.currency, &self.code, &terms).await?;
        let Some((id, version)) = added else {
            let mut problems = Problems::default();
            problems.add("code", "taken", "This market has a method with this code");
            return Err(CommandError::Invalid(problems));
        };
        tx.record(METHOD, id, "created");
        Ok(SavedMethod { id, version })
    }
}

impl Command for EditMethod {
    const NAME: &'static str = "shipping.edit_method";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedMethod;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMethod, CommandError> {
        let old = store::lock(tx.db(), self.id).await?;
        let old = old.ok_or(CommandError::NotFound("method"))?;
        let version = self.version.check(old.version)?;
        let all = markets(tx.db()).await?;
        let market = all.into_iter().find(|market| market.id == old.market);
        let mut countries = market.map(|market| market.countries).unwrap_or_default();
        // Staff could otherwise not change the name after a country has left the market.
        countries.extend(old.terms.countries.iter().cloned());
        let mut problems = Problems::default();
        let terms = wanted!(self).check(old.currency, &countries, &mut problems);
        problems.into_result()?;
        let id = old.id;
        if terms == old.terms {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedMethod { id, version });
        }
        store::save(tx.db(), id, version, &terms).await?;
        tx.record(METHOD, id, "edited");
        Ok(SavedMethod { id, version })
    }
}

/// Sets or takes away the weights of variants. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetWeights {
    /// 1 to 1,000 variants.
    pub weights: Vec<NewWeight>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewWeight {
    pub variant: i64,
    /// Of one piece with its packaging, 1 to 1,000,000,000. `None` takes it away.
    pub grams: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedWeights {
    /// How many are not as before.
    pub changed: u32,
}

impl Command for SetWeights {
    const NAME: &'static str = "shipping.set_weights";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedWeights;

    async fn run(&self, tx: &mut Tx) -> Result<SavedWeights, CommandError> {
        let mut problems = Problems::default();
        if !(1..=MOST_WEIGHTS).contains(&self.weights.len()) {
            problems.add("weights", "invalid", "Send 1 to 1000 weights");
            return Err(CommandError::Invalid(problems));
        }
        let ids: Vec<_> = self.weights.iter().map(|new| new.variant).collect();
        let kinds = delivery_kinds(tx.hooks())?;
        let known = variants(tx.db(), &kinds, &ids).await?;
        let known: HashSet<_> = known.iter().map(|variant| variant.id).collect();
        let mut named = HashSet::new();
        for (place, new) in self.weights.iter().enumerate() {
            let field = format!("weights[{place}].variant");
            if !named.insert(new.variant) {
                problems.add(&field, "repeated", "Name each variant once");
            } else if !known.contains(&new.variant) {
                problems.add(&field, "unknown", "This variant does not exist");
            }
            let field = format!("weights[{place}].grams");
            let is_valid = new
                .grams
                .is_none_or(|grams| (1..=MOST_GRAMS).contains(&grams));
            problems.check(is_valid, &field, "invalid", "Enter 1 to 1000000000 grams");
        }
        problems.into_result()?;
        let weights: Vec<_> = self
            .weights
            .iter()
            .map(|new| (new.variant, new.grams))
            .collect();
        let changed = store::set_weights(tx.db(), &weights).await?;
        if changed.is_empty() {
            tx.nothing_to_record();
        }
        for variant in &changed {
            tx.record(WEIGHT, *variant, "changed");
        }
        let changed = u32::try_from(changed.len()).unwrap_or(u32::MAX);
        Ok(SavedWeights { changed })
    }
}
