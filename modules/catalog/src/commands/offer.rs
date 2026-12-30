use std::collections::HashSet;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PRODUCT;
use crate::api::EDIT;
use crate::market::ChannelCode;
use crate::market::store::{self, Scope};
use crate::product::Found;

const MOST_PRODUCTS: usize = 1000;

/// Does a market or channel offer a product?
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OfferSetting {
    Yes,
    No,
    /// A channel follows its market, and a market follows its rule for all products.
    Default,
}

impl OfferSetting {
    pub(crate) fn of(offered: Option<bool>) -> Self {
        match offered {
            Some(true) => Self::Yes,
            Some(false) => Self::No,
            None => Self::Default,
        }
    }
}

/// Offers products in one market or channel, or not. The products themselves do not change.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetOffers {
    /// Either this or `channel`.
    pub market: Option<i64>,
    pub channel: Option<ChannelCode>,
    /// 1 to 1,000 products.
    pub products: Vec<i64>,
    pub offered: OfferSetting,
}

/// How many products have a different setting now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedOffers {
    pub changed: u32,
}

impl SetOffers {
    async fn scope(&self, tx: &mut Tx, found: &mut Found) -> Result<Option<Scope>, CommandError> {
        let (field, scope) = match (self.market, &self.channel) {
            (Some(id), None) => {
                let market = store::market(tx.db(), id).await;
                ("market", market.map(|market| Scope::Market(market.id)))
            }
            (None, Some(code)) => {
                let channel = store::channel(tx.db(), code).await;
                ("channel", channel.map(|channel| Scope::Channel(channel.id)))
            }
            _ => {
                let message = "Send either a market or a channel";
                found.add("market", "invalid", message);
                return Ok(None);
            }
        };
        match scope {
            Err(CommandError::NotFound(_)) => {
                found.add(field, "unknown", "This does not exist");
                Ok(None)
            }
            scope => scope.map(Some),
        }
    }
}

impl Command for SetOffers {
    const NAME: &'static str = "catalog.set_offers";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedOffers;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedOffers, CommandError> {
        if !(1..=MOST_PRODUCTS).contains(&self.products.len()) {
            let mut problems = Problems::default();
            problems.add("products", "invalid", "Send 1 to 1000 products");
            return Err(CommandError::Invalid(problems));
        }
        let mut found = Found::default();
        let scope = self.scope(tx, &mut found).await?;
        let known = store::lock_products(tx.db(), &self.products).await?;
        let known: HashSet<_> = known.into_iter().collect();
        let mut named = HashSet::new();
        for (place, id) in self.products.iter().enumerate() {
            let field = format!("products[{place}]");
            if !named.insert(*id) {
                found.add(field, "repeated", "Name each product once");
            } else if !known.contains(id) {
                found.add(field, "unknown", "This product does not exist");
            }
        }
        found.into_problems().into_result()?;
        let scope = scope.ok_or_else(|| CommandError::internal("an offer has no place"))?;
        let offered = match self.offered {
            OfferSetting::Yes => Some(true),
            OfferSetting::No => Some(false),
            OfferSetting::Default => None,
        };
        let changed = store::set_offers(tx.db(), scope, &self.products, offered).await?;
        if changed.is_empty() {
            tx.nothing_to_record();
        }
        for product in &changed {
            tx.record(PRODUCT, *product, "offers_changed");
        }
        let changed = u32::try_from(changed.len()).unwrap_or(u32::MAX);
        Ok(ChangedOffers { changed })
    }
}
