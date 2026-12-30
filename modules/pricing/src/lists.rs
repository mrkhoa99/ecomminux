//! Changes of price lists.

use std::collections::{BTreeSet, HashMap, HashSet};

use catalog::api::{delivery_kinds, markets, variants};
use customer::api::group_exists;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use ecomminux_kernel::money::UnitPrice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, PRICE_LIST, VARIANT};
use crate::check::Found;
use crate::commands::MOST_PRICES;
use crate::store;
use crate::store::lists::{PriceList, Step};

const MOST_PIECES: u32 = 1_000_000;

/// Adds a price list to a market.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddPriceList {
    /// It never changes.
    pub market: i64,
    /// Only customers in this group get its prices. Without it, everybody. It never changes.
    pub group: Option<i64>,
    pub name: String,
    /// Without it, the list is a draft.
    pub starts_at: Option<Time>,
    /// The first moment when it does not count any more. Without it, it has no end.
    pub ends_at: Option<Time>,
}

/// Replaces the name and the period together. A time that is missing is taken away.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditPriceList {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
    /// As in [`AddPriceList`]. While the list is running, it cannot move to another time in the past.
    pub starts_at: Option<Time>,
    pub ends_at: Option<Time>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedPriceList {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// Sets or removes prices of a list. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetListPrices {
    pub id: i64,
    /// 1 to 1,000 prices.
    pub prices: Vec<NewListPrice>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewListPrice {
    pub variant: i64,
    /// From how many pieces on it counts, up to 1,000,000. Without it, from one.
    pub quantity: Option<u32>,
    /// For one unit, in the currency of the market. `None` removes the price.
    pub price: Option<UnitPrice>,
    /// The version that the caller read, or `None` if there was no price.
    pub version: Option<Version>,
}

/// In the order of the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedListPrices {
    pub prices: Vec<SavedListPrice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedListPrice {
    pub variant: i64,
    pub quantity: u32,
    /// Send it with the next change of this price. `None` if there is no price any more.
    pub version: Option<Version>,
}

impl Command for AddPriceList {
    const NAME: &'static str = "pricing.add_price_list";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedPriceList;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPriceList, CommandError> {
        let mut found = Found::default();
        let all = markets(tx.db()).await?;
        if !all.iter().any(|market| market.id == self.market) {
            found.add("market", "unknown", "This market does not exist");
        }
        if let Some(group) = self.group
            && !group_exists(tx.db(), group).await?
        {
            found.add("group", "unknown", "This group does not exist");
        }
        let name = found.name(&self.name);
        let (starts_at, ends_at) = found.period(self.starts_at, self.ends_at);
        found.into_problems().into_result()?;
        let place = (self.market, self.group);
        let (id, version) = store::lists::add(tx.db(), place, name, starts_at, ends_at).await?;
        tx.record(PRICE_LIST, id, "created");
        Ok(SavedPriceList { id, version })
    }
}

impl Command for EditPriceList {
    const NAME: &'static str = "pricing.edit_price_list";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedPriceList;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPriceList, CommandError> {
        let old = store::lists::lock(tx.db(), self.id).await?;
        let old = old.ok_or(CommandError::NotFound("price list"))?;
        let version = self.version.check(old.version)?;
        let now = store::now(tx.db()).await?;
        let mut found = Found::default();
        let name = found.name(&self.name);
        let (starts_at, ends_at) = found.period(self.starts_at, self.ends_at);
        let next = old.next(starts_at, ends_at, now);
        if next == Next::Refused {
            let message = "The list is running, so its start cannot move to another past time";
            found.add("starts_at", "running", message);
        }
        found.into_problems().into_result()?;
        let is_same_period = (old.starts_at, old.ends_at) == (starts_at, ends_at);
        if is_same_period && old.name == name {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedPriceList {
                id: old.id,
                version,
            });
        }
        let since = if next == Next::BeginsAnew {
            store::lists::keep_past(tx.db(), old.id, now, None).await?;
            now
        } else {
            old.since
        };
        let new = PriceList {
            name: name.to_owned(),
            starts_at,
            ends_at,
            version,
            since,
            ..old
        };
        store::lists::save(tx.db(), &new).await?;
        tx.record(PRICE_LIST, new.id, "edited");
        if !is_same_period {
            tx.record(PRICE_LIST, new.id, "period_changed");
        }
        Ok(SavedPriceList {
            id: new.id,
            version,
        })
    }
}

impl SetListPrices {
    async fn check(&self, tx: &mut Tx, market: i64) -> Result<(), CommandError> {
        let mut found = Found::default();
        if !(1..=MOST_PRICES).contains(&self.prices.len()) {
            found.add("prices", "invalid", "Send 1 to 1000 prices");
            return Err(CommandError::Invalid(found.into_problems()));
        }
        let all = markets(tx.db()).await?;
        let market = all.iter().find(|known| known.id == market);
        let market = market.ok_or_else(|| CommandError::internal("a market is missing"))?;
        let ids: Vec<_> = self.prices.iter().map(|price| price.variant).collect();
        let kinds = delivery_kinds(tx.hooks())?;
        let known = variants(tx.db(), &kinds, &ids).await?;
        let known: HashSet<_> = known.iter().map(|variant| variant.id).collect();
        let mut named = HashSet::new();
        for (place, new) in self.prices.iter().enumerate() {
            let field = |name: &str| format!("prices[{place}].{name}");
            if !named.insert(new.step()) {
                let message = "Name each variant once for a quantity";
                found.add(field("variant"), "repeated", message);
            } else if !known.contains(&new.variant) {
                found.add(field("variant"), "unknown", "This variant does not exist");
            }
            if !(1..=MOST_PIECES).contains(&new.step().1) {
                found.add(field("quantity"), "invalid", "Enter 1 to 1000000");
            }
            if let Some(price) = new.price {
                found.price(field("price"), price, market.currency);
            }
        }
        found.into_problems().into_result()
    }
}

impl NewListPrice {
    fn step(&self) -> Step {
        (self.variant, self.quantity.unwrap_or(1))
    }
}

impl Command for SetListPrices {
    const NAME: &'static str = "pricing.set_list_prices";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedListPrices;

    async fn run(&self, tx: &mut Tx) -> Result<SavedListPrices, CommandError> {
        // Whoever has the list also has its prices.
        let list = store::lists::lock(tx.db(), self.id).await?;
        let list = list.ok_or(CommandError::NotFound("price list"))?;
        self.check(tx, list.market).await?;
        let steps: Vec<_> = self.prices.iter().map(NewListPrice::step).collect();
        let before = store::lists::find_prices(tx.db(), list.id, &steps).await?;
        let mut changes = Vec::new();
        for (step, new) in steps.iter().zip(&self.prices) {
            let old = before.get(step);
            if old.map(|(_, version)| *version) != new.version {
                return Err(CommandError::Conflict("a price has changed"));
            }
            if old.map(|(price, _)| *price) != new.price {
                changes.push((*step, new.price));
            }
        }
        let mut versions = HashMap::new();
        if changes.is_empty() {
            tx.nothing_to_record();
        } else {
            let now = store::now(tx.db()).await?;
            let changed: Vec<_> = changes.iter().map(|((variant, _), _)| *variant).collect();
            // Only those for one piece have a past.
            let single = changes.iter().filter(|((_, quantity), _)| *quantity == 1);
            let single: Vec<_> = single.map(|((variant, _), _)| *variant).collect();
            store::lists::keep_past(tx.db(), list.id, now, Some(&single)).await?;
            versions = store::lists::save_prices(tx.db(), list.id, &changes, now).await?;
            tx.record(PRICE_LIST, list.id, "prices_changed");
            for variant in changed.into_iter().collect::<BTreeSet<_>>() {
                tx.record(VARIANT, variant, "list_price_changed");
            }
        }
        let prices = steps.iter().zip(&self.prices).map(|(step, new)| {
            let version = versions.get(step).copied().or(new.version);
            SavedListPrice {
                variant: step.0,
                quantity: step.1,
                version: new.price.and(version),
            }
        });
        let prices = prices.collect();
        Ok(SavedListPrices { prices })
    }
}

/// What a new period does to a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// What counted stays as it was, and only the end can be another one.
    GoesOn,
    /// The old period is over now, and becomes the past.
    BeginsAnew,
    /// It would change what has been.
    Refused,
}

impl PriceList {
    fn is_running(&self, now: i64) -> bool {
        self.starts_at.is_some_and(|start| start <= now) && self.ends_at.is_none_or(|end| end > now)
    }

    fn next(&self, starts_at: Option<i64>, ends_at: Option<i64>, now: i64) -> Next {
        if (self.starts_at, self.ends_at) == (starts_at, ends_at) {
            return Next::GoesOn;
        }
        if !self.is_running(now) {
            return Next::BeginsAnew;
        }
        if self.starts_at != starts_at {
            return match starts_at {
                Some(start) if start <= now => Next::Refused,
                _ => Next::BeginsAnew,
            };
        }
        match ends_at {
            Some(end) if end <= now => Next::BeginsAnew,
            _ => Next::GoesOn,
        }
    }
}
