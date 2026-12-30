use std::collections::HashSet;

use catalog::api::{delivery_kinds, markets, variants};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use ecomminux_kernel::money::{Currency, UnitPrice};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, VARIANT};
use crate::check::Found;
use crate::store;

pub(crate) const MOST_PRICES: usize = 1000;

/// Sets or removes the prices of variants in one market. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetBasePrices {
    pub market: i64,
    /// 1 to 1,000 variants.
    pub prices: Vec<NewBasePrice>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewBasePrice {
    pub variant: i64,
    /// In the currency of the market. `None` removes the price. Zero means free.
    pub price: Option<UnitPrice>,
    /// The version that the caller read, or `None` if there was no price.
    pub version: Option<Version>,
}

/// In the order of the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedBasePrices {
    pub prices: Vec<SavedBasePrice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedBasePrice {
    pub variant: i64,
    /// Send it with the next change of this price. `None` if there is no price any more.
    pub version: Option<Version>,
}

impl SetBasePrices {
    async fn check(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let mut found = Found::default();
        if !(1..=MOST_PRICES).contains(&self.prices.len()) {
            found.add("prices", "invalid", "Send 1 to 1000 prices");
            return Err(CommandError::Invalid(found.into_problems()));
        }
        let all = markets(tx.db()).await?;
        let market = all.iter().find(|market| market.id == self.market);
        let currency: Option<Currency> = market.map(|market| market.currency);
        if currency.is_none() {
            found.add("market", "unknown", "This market does not exist");
        }
        let ids: Vec<_> = self.prices.iter().map(|price| price.variant).collect();
        let kinds = delivery_kinds(tx.hooks())?;
        let known = variants(tx.db(), &kinds, &ids).await?;
        let known: HashSet<_> = known.iter().map(|variant| variant.id).collect();
        let mut named = HashSet::new();
        for (place, new) in self.prices.iter().enumerate() {
            let field = |name: &str| format!("prices[{place}].{name}");
            if !named.insert(new.variant) {
                found.add(field("variant"), "repeated", "Name each variant once");
            } else if !known.contains(&new.variant) {
                found.add(field("variant"), "unknown", "This variant does not exist");
            }
            if let (Some(price), Some(currency)) = (new.price, currency) {
                found.price(field("price"), price, currency);
            }
        }
        found.into_problems().into_result()
    }
}

impl Command for SetBasePrices {
    const NAME: &'static str = "pricing.set_base_prices";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedBasePrices;

    async fn run(&self, tx: &mut Tx) -> Result<SavedBasePrices, CommandError> {
        self.check(tx).await?;
        const CHANGED: CommandError = CommandError::Conflict("a price has changed");
        let place = |price: &NewBasePrice| (price.variant, self.market);
        let places: Vec<_> = self.prices.iter().map(place).collect();
        let before = store::lock(tx.db(), &places).await?;
        let mut changes = Vec::new();
        for (place, new) in places.iter().zip(&self.prices) {
            let old = before.get(place);
            if old.map(|old| old.version) != new.version {
                return Err(CHANGED);
            }
            if old.map(|old| old.price) != new.price {
                changes.push((*place, new.price));
            }
        }
        if changes.is_empty() {
            tx.nothing_to_record();
        }
        let versions = store::save(tx.db(), &before, &changes).await?;
        let versions = versions.ok_or(CHANGED)?;
        for ((variant, _), _) in &changes {
            tx.record(VARIANT, *variant, "base_price_changed");
        }
        let prices = places.iter().zip(&self.prices).map(|(place, new)| {
            let version = versions.get(place).copied().or(new.version);
            SavedBasePrice {
                variant: new.variant,
                version: new.price.and(version),
            }
        });
        let prices = prices.collect();
        Ok(SavedBasePrices { prices })
    }
}
