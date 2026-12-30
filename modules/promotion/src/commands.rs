//! Changes of promotions.

use std::collections::HashSet;

use catalog::api::{known_categories, known_products, markets};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, PROMOTION};
use crate::check::{Terms, Wanted};
use crate::store;

/// Adds a promotion to a market. Exactly one of `percent`, `amount`, and `buy` with `free` says what it takes off.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddPromotion {
    /// It never changes.
    pub market: i64,
    /// It counts only in a cart with one of its codes, see [`AddCoupons`](crate::api::AddCoupons). It never changes. Without it,
    /// the promotion is for everybody.
    pub needs_code: Option<bool>,
    pub name: String,
    /// Without it, the promotion is a draft.
    pub starts_at: Option<Time>,
    /// The first moment when it does not count any more. Without it, it has no end.
    pub ends_at: Option<Time>,
    /// Such as `12.5`, up to 100.
    pub percent: Option<String>,
    pub amount: Option<Amount>,
    /// After this many bought pieces, `free` more cost nothing.
    pub buy: Option<u32>,
    pub free: Option<u32>,
    /// Up to 1,000. Without products and categories, it is for all.
    pub products: Option<Vec<i64>>,
    /// With everything inside them.
    pub categories: Option<Vec<i64>>,
    /// What its products must cost together, before any discount.
    pub minimum: Option<Amount>,
    /// The largest discount for one cart. Not allowed with `amount`.
    pub most: Option<Amount>,
    /// It can count together with others that also have this. Without it, no.
    pub combines: Option<bool>,
}

/// Replaces everything except the market and `needs_code`. What is missing is taken away. The fields are as in [`AddPromotion`].
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditPromotion {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
    pub starts_at: Option<Time>,
    pub ends_at: Option<Time>,
    pub percent: Option<String>,
    pub amount: Option<Amount>,
    pub buy: Option<u32>,
    pub free: Option<u32>,
    pub products: Option<Vec<i64>>,
    pub categories: Option<Vec<i64>>,
    pub minimum: Option<Amount>,
    pub most: Option<Amount>,
    pub combines: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedPromotion {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// Both commands have these fields, and a client sends them without another level.
macro_rules! wanted {
    ($command:expr) => {
        Wanted {
            name: $command.name.clone(),
            starts_at: $command.starts_at,
            ends_at: $command.ends_at,
            percent: $command.percent.clone(),
            amount: $command.amount,
            buy: $command.buy,
            free: $command.free,
            products: $command.products.clone(),
            categories: $command.categories.clone(),
            minimum: $command.minimum,
            most: $command.most,
            combines: $command.combines,
        }
    };
}

/// Refuses products and categories that do not exist. Those of `old` can stay, because staff could otherwise not change the name
/// after a category was deleted.
async fn check_ids(
    tx: &mut Tx,
    new: &Terms,
    old: Option<&Terms>,
    problems: &mut Problems,
) -> Result<(), CommandError> {
    let added = |ids: &[i64], old: Option<&Vec<i64>>| -> Vec<i64> {
        let old: HashSet<_> = old.into_iter().flatten().collect();
        let ids = ids.iter().filter(|id| !old.contains(id));
        ids.copied().collect()
    };
    let products = added(&new.products, old.map(|old| &old.products));
    if !products.is_empty() {
        let known = known_products(tx.db(), &products).await?;
        let is_valid = known.len() == products.len();
        let message = "One of these products does not exist";
        problems.check(is_valid, "products", "unknown", message);
    }
    let categories = added(&new.categories, old.map(|old| &old.categories));
    if !categories.is_empty() {
        let known = known_categories(tx.db(), &categories).await?;
        let is_valid = known.len() == categories.len();
        let message = "One of these categories does not exist";
        problems.check(is_valid, "categories", "unknown", message);
    }
    Ok(())
}

/// The problems, if there are any. Without one, there are terms.
fn finish(terms: Option<Terms>, problems: Problems) -> Result<Terms, CommandError> {
    problems.into_result()?;
    terms.ok_or_else(|| CommandError::internal("a promotion has no terms"))
}

impl Command for AddPromotion {
    const NAME: &'static str = "promotion.add_promotion";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedPromotion;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPromotion, CommandError> {
        let mut problems = Problems::default();
        let all = markets(tx.db()).await?;
        let Some(market) = all.iter().find(|market| market.id == self.market) else {
            problems.add("market", "unknown", "This market does not exist");
            return Err(CommandError::Invalid(problems));
        };
        let terms = wanted!(self).check(market.currency, &mut problems);
        let terms = finish(terms, problems)?;
        let mut problems = Problems::default();
        check_ids(tx, &terms, None, &mut problems).await?;
        problems.into_result()?;
        let needs_code = self.needs_code.unwrap_or(false);
        let (id, version) =
            store::add(tx.db(), market.id, market.currency, needs_code, &terms).await?;
        tx.record(PROMOTION, id, "created");
        Ok(SavedPromotion { id, version })
    }
}

impl Command for EditPromotion {
    const NAME: &'static str = "promotion.edit_promotion";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedPromotion;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPromotion, CommandError> {
        let old = store::lock(tx.db(), self.id).await?;
        let old = old.ok_or(CommandError::NotFound("promotion"))?;
        let version = self.version.check(old.version)?;
        let mut problems = Problems::default();
        let terms = wanted!(self).check(old.currency, &mut problems);
        let terms = finish(terms, problems)?;
        let mut problems = Problems::default();
        check_ids(tx, &terms, Some(&old.terms), &mut problems).await?;
        problems.into_result()?;
        let id = old.id;
        if terms == old.terms {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedPromotion { id, version });
        }
        store::save(tx.db(), id, version, &terms).await?;
        tx.record(PROMOTION, id, "edited");
        Ok(SavedPromotion { id, version })
    }
}
