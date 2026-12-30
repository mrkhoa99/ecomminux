//! Where and how a shop sells. The database is only in `store`.

mod code;
mod country;
pub(crate) mod store;

use std::collections::HashSet;

use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::Version;
use ecomminux_kernel::money::Currency;
use schemars::JsonSchema;
use serde::Serialize;

use crate::product::Found;

pub use code::ChannelCode;
pub use country::is_country;

/// A group of countries with one currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Market {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) currency: Currency,
    /// In the order of the alphabet.
    pub(crate) countries: Vec<String>,
    /// Is it for all countries that no other market has? Then its own list is empty.
    pub(crate) rest: bool,
    /// Does it offer products that have no setting?
    pub(crate) offers_all: bool,
    pub(crate) open: bool,
    /// For showing times.
    pub(crate) time_zone: TimeZone,
}

/// What another module needs to know about a market. The code never changes. The currency changes only while no module has an amount
/// in it, see [`BEFORE_CHANGE_CURRENCY`](crate::api::BEFORE_CHANGE_CURRENCY).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MarketInfo {
    pub id: i64,
    pub code: String,
    pub currency: Currency,
    /// Where it sells now, in the order of the alphabet.
    pub countries: Vec<String>,
}

/// One way to sell in a market, such as a website.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Channel {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) market: i64,
    pub(crate) open: bool,
    /// `None` for that of the market.
    pub(crate) time_zone: Option<TimeZone>,
}

/// What another module needs to show what was bought in a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChannelPlace {
    pub code: ChannelCode,
    /// The one that counts now: its own, or that of its market.
    pub time_zone: TimeZone,
}

/// What a module gets that has amounts for a market.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CurrencyChange {
    pub market: i64,
    pub before: Currency,
    pub after: Currency,
}

/// Checks the codes, and sorts them. `taken` are those of other markets.
pub(crate) fn check_countries(
    countries: &[String],
    taken: &[String],
    found: &mut Found,
) -> Vec<String> {
    let mut named = HashSet::new();
    for (place, code) in countries.iter().enumerate() {
        let field = format!("countries[{place}]");
        if !is_country(code) {
            let message = "Enter a country code with two letters, such as FR or GB";
            found.add(field, "invalid", message);
        } else if !named.insert(code) {
            found.add(field, "repeated", "Name each country once");
        } else if taken.contains(code) {
            found.add(field, "taken", "Another market has this country");
        }
    }
    let mut sorted = countries.to_vec();
    sorted.sort_unstable();
    sorted
}
