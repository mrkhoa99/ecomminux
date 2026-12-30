//! Which locations sell in a market.

use std::collections::HashSet;

use catalog::api::markets;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgExecutor;

use crate::api::{MANAGE_LOCATIONS, MARKET};
use crate::check::Found;
use crate::store::{self, reservations};

const MOST_LOCATIONS: usize = 100;

/// Sets from where the orders of a market are sent. Reservations stay as they are.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetMarketLocations {
    pub market: i64,
    /// The version that the caller read, or `None` if nobody has set them.
    pub version: Option<Version>,
    /// The first choice first. At most 100, and none to sell nothing that needs stock.
    pub locations: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedMarketLocations {
    /// Send it with the next change.
    pub version: Version,
}

pub(crate) async fn check_market(db: impl PgExecutor<'_>, id: i64) -> Result<(), CommandError> {
    let all = markets(db).await?;
    let found = all.iter().any(|market| market.id == id);
    found.then_some(()).ok_or(CommandError::NotFound("market"))
}

const CHANGED: CommandError = CommandError::Conflict("the locations of the market have changed");

impl Command for SetMarketLocations {
    const NAME: &'static str = "inventory.set_market_locations";
    const ACCESS: Access = Access::Needs(&MANAGE_LOCATIONS);
    type Output = SavedMarketLocations;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMarketLocations, CommandError> {
        check_market(tx.db(), self.market).await?;
        let mut found = Found::default();
        if self.locations.len() > MOST_LOCATIONS {
            found.add("locations", "too_many", "Send at most 100 locations");
            return Err(CommandError::Invalid(found.into_problems()));
        }
        let all = store::all_locations(tx.db()).await?;
        let mut named = HashSet::new();
        for (place, id) in self.locations.iter().enumerate() {
            let field = format!("locations[{place}]");
            if !named.insert(id) {
                found.add(field, "repeated", "Name each location once");
            } else if !all.iter().any(|location| location.id == *id) {
                found.add(field, "unknown", "This location does not exist");
            }
        }
        found.into_problems().into_result()?;

        let (db, market) = (tx.db(), self.market);
        let old = reservations::lock_market(db, market).await?;
        let version = match (old, self.version) {
            (None, None) => {
                if !reservations::add_market(db, market, &self.locations).await? {
                    return Err(CHANGED);
                }
                Version::new(1)
            }
            (Some(old), Some(read)) => {
                let version = read.check(old.version)?;
                if old.locations == self.locations {
                    tx.nothing_to_record();
                    let version = old.version;
                    return Ok(SavedMarketLocations { version });
                }
                reservations::save_market(db, market, version, &self.locations).await?;
                version
            }
            _ => return Err(CHANGED),
        };
        tx.record(MARKET, market, "edited");
        Ok(SavedMarketLocations { version })
    }
}
