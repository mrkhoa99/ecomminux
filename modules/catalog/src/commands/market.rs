use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use ecomminux_kernel::money::Currency;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{BEFORE_CHANGE_CURRENCY, MANAGE_MARKETS};
use crate::delivery::is_name;
use crate::market::{Channel, ChannelCode, CurrencyChange, Market, check_countries, store};
use crate::product::Found;
use crate::tags;

/// The kinds of these entries in the change log.
const MARKET: &str = "catalog.market";
const CHANNEL: &str = "catalog.channel";

const MOST_MARKETS: i64 = 250;
const MOST_CHANNELS: i64 = 500;

/// The answer of a change of a market or channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedPlace {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

fn check_code(code: &str, is_taken: bool, found: &mut Found) {
    if !is_name(code) {
        let message = "Enter 1 to 40 lowercase letters, digits or underscores";
        found.add("code", "invalid", message);
    } else if is_taken {
        found.add("code", "taken", "This code is already used");
    }
}

/// `None` for a wrong name, which is then in `found`.
async fn read_time_zone(
    tx: &mut Tx,
    name: &str,
    found: &mut Found,
) -> Result<Option<TimeZone>, CommandError> {
    if let Some(zone) = TimeZone::find(name.trim())
        && store::knows_time_zone(tx.db(), &zone).await?
    {
        return Ok(Some(zone));
    }
    let message = "Enter a time zone, such as Europe/Paris";
    found.add("time_zone", "unknown", message);
    Ok(None)
}

/// Adds a market. It is closed, unless the request says something else.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddMarket {
    /// 1 to 40 lowercase letters, digits or underscores. It never changes.
    pub code: String,
    pub name: String,
    /// It can change until something has a price.
    pub currency: Currency,
    /// Codes with two letters, such as `FR`.
    pub countries: Option<Vec<String>>,
    /// Is it for all countries that no other market has? Then it has no list of its own.
    pub rest: Option<bool>,
    /// Does it offer products that have no setting? Without it, yes.
    pub offers_all: Option<bool>,
    pub open: Option<bool>,
    /// For showing times, such as `Europe/Paris`. Without it, UTC.
    pub time_zone: Option<String>,
}

impl Command for AddMarket {
    const NAME: &'static str = "catalog.add_market";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedPlace;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPlace, CommandError> {
        store::lock(tx.db()).await?;
        let [(count, is_taken), _] = store::count(tx.db(), &self.code).await?;
        if count >= MOST_MARKETS {
            let message = "a shop can have at most 250 markets";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        check_code(&self.code, is_taken, &mut found);
        let name = found.text("name", &self.name, 100);
        let taken = store::countries_except(tx.db(), 0).await?;
        let countries = self.countries.as_deref().unwrap_or_default();
        let countries = check_countries(countries, &taken, &mut found);
        let rest = self.rest.unwrap_or(false);
        check_rest(tx, (0, rest), &countries, &mut found).await?;
        let time_zone = match &self.time_zone {
            Some(name) => read_time_zone(tx, name, &mut found).await?,
            None => None,
        };
        found.into_problems().into_result()?;
        let version = Version::new(1);
        let market = Market {
            id: 0,
            version,
            code: self.code.clone(),
            name,
            currency: self.currency,
            countries,
            rest,
            offers_all: self.offers_all.unwrap_or(true),
            open: self.open.unwrap_or(false),
            time_zone: time_zone.unwrap_or_default(),
        };
        let id = store::insert_market(tx.db(), &market).await?;
        tx.record(MARKET, id, "created");
        Ok(SavedPlace { id, version })
    }
}

async fn check_rest(
    tx: &mut Tx,
    (market, rest): (i64, bool),
    countries: &[String],
    found: &mut Found,
) -> Result<(), CommandError> {
    if !rest {
        return Ok(());
    }
    if !countries.is_empty() {
        let message = "A market for all other countries has no list of its own";
        found.add("countries", "invalid", message);
    }
    if store::other_has_rest(tx.db(), market).await? {
        found.add("rest", "taken", "Another market has all other countries");
    }
    Ok(())
}

/// Asks all modules whether they have an amount in this market, and keeps new ones out.
async fn check_currency(tx: &mut Tx, change: CurrencyChange) -> Result<(), CommandError> {
    // Once without the lock, so that a wrong request does not stop a shop that is open.
    BEFORE_CHANGE_CURRENCY.run(tx, &change).await?;
    store::lock_out_readers(tx.db()).await?;
    BEFORE_CHANGE_CURRENCY.run(tx, &change).await
}

/// Changes only what is given.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditMarket {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    /// Refused if something has a price already.
    pub currency: Option<Currency>,
    /// The complete new list.
    pub countries: Option<Vec<String>>,
    /// Is it for all countries that no other market has?
    pub rest: Option<bool>,
    pub offers_all: Option<bool>,
    pub open: Option<bool>,
    /// Orders and invoices that exist keep the old one.
    pub time_zone: Option<String>,
}

impl Command for EditMarket {
    const NAME: &'static str = "catalog.edit_market";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedPlace;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPlace, CommandError> {
        store::lock(tx.db()).await?;
        let id = self.id;
        let before = store::market(tx.db(), id).await?;
        let next = self.version.check(before.version)?;
        let mut after = before.clone();
        let mut found = Found::default();
        if let Some(name) = &self.name {
            after.name = found.text("name", name, 100);
        }
        if let Some(countries) = &self.countries {
            let taken = store::countries_except(tx.db(), id).await?;
            after.countries = check_countries(countries, &taken, &mut found);
        }
        after.rest = self.rest.unwrap_or(before.rest);
        check_rest(tx, (id, after.rest), &after.countries, &mut found).await?;
        after.currency = self.currency.unwrap_or(before.currency);
        after.offers_all = self.offers_all.unwrap_or(before.offers_all);
        if let Some(name) = &self.time_zone {
            let zone = read_time_zone(tx, name, &mut found).await?;
            after.time_zone = zone.unwrap_or(after.time_zone);
        }
        after.open = self.open.unwrap_or(before.open);
        found.into_problems().into_result()?;
        if after == before {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedPlace { id, version });
        }
        let has_new_currency = after.currency != before.currency;
        if has_new_currency {
            let change = CurrencyChange {
                market: id,
                before: before.currency,
                after: after.currency,
            };
            check_currency(tx, change).await?;
        }
        after.version = next;
        store::update_market(tx.db(), &after).await?;
        tx.record(MARKET, id, "edited");
        if after.open != before.open || has_new_currency {
            for channel in store::channels_of(tx.db(), id).await? {
                tx.clear(tags::channel(channel));
            }
        }
        if after.offers_all != before.offers_all {
            tx.record(MARKET, id, "offers_all_changed");
        }
        Ok(SavedPlace { id, version: next })
    }
}

/// Adds a channel to a market. It is closed, unless the request says something else.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddChannel {
    /// 1 to 40 lowercase letters, digits or underscores. It never changes.
    pub code: String,
    pub name: String,
    /// It never changes.
    pub market: i64,
    pub open: Option<bool>,
    /// For showing times, such as `Europe/Paris`. Without it, that of the market.
    pub time_zone: Option<String>,
}

impl Command for AddChannel {
    const NAME: &'static str = "catalog.add_channel";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedPlace;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPlace, CommandError> {
        store::lock(tx.db()).await?;
        let [_, (count, is_taken)] = store::count(tx.db(), &self.code).await?;
        if count >= MOST_CHANNELS {
            let message = "a shop can have at most 500 channels";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        check_code(&self.code, is_taken, &mut found);
        let name = found.text("name", &self.name, 100);
        match store::market(tx.db(), self.market).await {
            Err(CommandError::NotFound(_)) => {
                found.add("market", "unknown", "This market does not exist");
            }
            market => drop(market?),
        }
        let time_zone = match self.time_zone.as_deref() {
            None | Some("") => None,
            Some(name) => read_time_zone(tx, name, &mut found).await?,
        };
        found.into_problems().into_result()?;
        let version = Version::new(1);
        let channel = Channel {
            id: 0,
            version,
            code: self.code.clone(),
            name,
            market: self.market,
            open: self.open.unwrap_or(false),
            time_zone,
        };
        let id = store::insert_channel(tx.db(), &channel).await?;
        tx.record(CHANNEL, id, "created");
        Ok(SavedPlace { id, version })
    }
}

/// Changes only what is given.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditChannel {
    pub channel: ChannelCode,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    pub open: Option<bool>,
    /// An empty text means that of the market.
    pub time_zone: Option<String>,
}

impl Command for EditChannel {
    const NAME: &'static str = "catalog.edit_channel";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedPlace;

    async fn run(&self, tx: &mut Tx) -> Result<SavedPlace, CommandError> {
        store::lock(tx.db()).await?;
        let before = store::channel(tx.db(), &self.channel).await?;
        let id = before.id;
        let next = self.version.check(before.version)?;
        let mut after = before.clone();
        let mut found = Found::default();
        if let Some(name) = &self.name {
            after.name = found.text("name", name, 100);
        }
        match self.time_zone.as_deref() {
            None => {}
            Some("") => after.time_zone = None,
            Some(name) => after.time_zone = read_time_zone(tx, name, &mut found).await?,
        }
        after.open = self.open.unwrap_or(before.open);
        found.into_problems().into_result()?;
        if after == before {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedPlace { id, version });
        }
        after.version = next;
        store::update_channel(tx.db(), &after).await?;
        tx.record(CHANNEL, id, "edited");
        if after.open != before.open {
            tx.clear(tags::channel(id));
        }
        Ok(SavedPlace { id, version: next })
    }
}
