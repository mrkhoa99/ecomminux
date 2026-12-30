//! Changes of rates, settings and classes.

use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use catalog::api::{is_country, known_products, markets};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use ecomminux_kernel::money::Rate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgConnection;

use crate::api::{COUNTRY, EDIT, MARKET, PRODUCT};
use crate::calculate::{ClassRate, STANDARD};
use crate::store::{self, Settings};
use crate::taxes::wrong;

pub(crate) const MOST_PRODUCTS: usize = 1000;
const MOST_RATES: usize = 100;
const LONGEST_CLASS: usize = 40;

/// The beginning of the year 2200.
const LAST_START: Duration = Duration::from_secs(7_258_118_400);

/// Replaces all rates of a country. One for `standard` without a start is needed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetTaxRates {
    /// Such as `FR`.
    pub country: String,
    /// The version that the caller read, or `None` if there were no rates.
    pub version: Option<Version>,
    /// 1 to 100.
    pub rates: Vec<NewTaxRate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewTaxRate {
    /// 1 to 40 lowercase letters, digits or underscores.
    pub class: String,
    /// 0 to 100 with up to 4 decimals and without the sign, such as `5.5`.
    pub percent: String,
    /// From this moment on, it counts instead of the one before. Without it, it counts always.
    pub starts_at: Option<Time>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedTax {
    /// Send it with the next change.
    pub version: Version,
}

/// Replaces the settings of a market.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetTaxSettings {
    pub market: i64,
    /// The version that the caller read, or `None` if there were no settings.
    pub version: Option<Version>,
    pub prices_include_tax: bool,
    /// Without it, shipping has the rates of the goods, in proportion to their value.
    pub shipping_class: Option<String>,
}

/// Gives products a class. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetProductTaxClass {
    /// `standard`, or one that a country has.
    pub class: String,
    /// 1 to 1,000.
    pub products: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedClasses {
    /// How many are not as before.
    pub changed: u32,
}

/// The version for the change. `None` for something new.
fn next_version(
    old: Option<Version>,
    read: Option<Version>,
    name: &'static str,
) -> Result<Option<Version>, CommandError> {
    match (old, read) {
        (Some(old), Some(read)) => read.check(old).map(Some),
        (None, None) => Ok(None),
        (None, Some(_)) => Err(CommandError::NotFound(name)),
        (Some(_), None) => Err(added_meanwhile()),
    }
}

fn added_meanwhile() -> CommandError {
    CommandError::Conflict("somebody has set this already, so read it first")
}

impl SetTaxRates {
    fn check(&self) -> Result<Vec<ClassRate>, CommandError> {
        let mut problems = Problems::default();
        if !is_country(&self.country) {
            let message = "Enter a country code with two letters, such as FR or GB";
            problems.add("country", "unknown", message);
        }
        if !(1..=MOST_RATES).contains(&self.rates.len()) {
            problems.add("rates", "invalid", "Send 1 to 100 rates");
            return Err(CommandError::Invalid(problems));
        }
        let mut rates = Vec::new();
        let mut named = HashSet::new();
        for (place, new) in self.rates.iter().enumerate() {
            let field = |name: &str| format!("rates[{place}].{name}");
            let message = "Enter 1 to 40 lowercase letters, digits or underscores";
            problems.check(is_class(&new.class), &field("class"), "invalid", message);
            let starts_at = new.starts_at.map(|time| time.0);
            let first = SystemTime::UNIX_EPOCH;
            if starts_at.is_some_and(|at| at < first || at > first + LAST_START) {
                let message = "Enter a time from 1970 to 2200";
                problems.add(field("starts_at"), "invalid", message);
            } else if !named.insert((&new.class, starts_at)) {
                let message = "Name each class once for a start";
                problems.add(field("starts_at"), "repeated", message);
            }
            let rate = Rate::percent(&new.percent).ok();
            let hundred = Rate::from_millionths(1_000_000);
            let is_valid = |rate: &Rate| (Rate::from_millionths(0)..=hundred).contains(rate);
            let Some(rate) = rate.filter(is_valid) else {
                let message = "Enter 0 to 100 with up to 4 decimals, such as 5.5";
                problems.add(field("percent"), "invalid", message);
                continue;
            };
            rates.push(ClassRate {
                class: new.class.clone(),
                starts_at,
                rate,
            });
        }
        if !named.contains(&(&STANDARD.to_owned(), None)) {
            let message = "Send a rate for standard without a start";
            problems.add("rates", "required", message);
        }
        problems.into_result()?;
        rates.sort_unstable();
        Ok(rates)
    }
}

impl Command for SetTaxRates {
    const NAME: &'static str = "tax.set_rates";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedTax;

    async fn run(&self, tx: &mut Tx) -> Result<SavedTax, CommandError> {
        let old = store::lock_country(tx.db(), &self.country).await?;
        let old_version = old.as_ref().map(|old| old.version);
        let version = next_version(old_version, self.version, "tax rates")?;
        let rates = self.check()?;
        let (Some(old), Some(version)) = (old, version) else {
            let added = store::add_country(tx.db(), &self.country, &rates).await?;
            let (id, version) = added.ok_or_else(added_meanwhile)?;
            tx.record(COUNTRY, id, "created");
            return Ok(SavedTax { version });
        };
        if old.rates == rates {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedTax { version });
        }
        store::save_country(tx.db(), old.id, version, &rates).await?;
        tx.record(COUNTRY, old.id, "edited");
        Ok(SavedTax { version })
    }
}

impl Command for SetTaxSettings {
    const NAME: &'static str = "tax.set_settings";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedTax;

    async fn run(&self, tx: &mut Tx) -> Result<SavedTax, CommandError> {
        let all = markets(tx.db()).await?;
        if !all.iter().any(|market| market.id == self.market) {
            return Err(wrong("market", "unknown", "This market does not exist"));
        }
        let old = store::lock_market(tx.db(), self.market).await?;
        let old_version = old.as_ref().map(|(version, _)| *version);
        let version = next_version(old_version, self.version, "tax settings")?;
        let new = Settings {
            prices_include_tax: self.prices_include_tax,
            shipping_class: self.shipping_class.clone(),
        };
        if let Some(class) = &new.shipping_class {
            // Otherwise, staff could not change the other setting after a class has gone.
            let old = old
                .as_ref()
                .and_then(|(_, old)| old.shipping_class.as_ref());
            if old != Some(class) {
                check_class(tx.db(), "shipping_class", class).await?;
            }
        }
        let (Some((old_version, old)), Some(version)) = (old, version) else {
            let added = store::add_market(tx.db(), self.market, &new).await?;
            let version = added.ok_or_else(added_meanwhile)?;
            tx.record(MARKET, self.market, "created");
            return Ok(SavedTax { version });
        };
        if old == new {
            tx.nothing_to_record();
            return Ok(SavedTax {
                version: old_version,
            });
        }
        store::save_market(tx.db(), self.market, version, &new).await?;
        tx.record(MARKET, self.market, "edited");
        Ok(SavedTax { version })
    }
}

impl Command for SetProductTaxClass {
    const NAME: &'static str = "tax.set_product_class";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedClasses;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedClasses, CommandError> {
        if !(1..=MOST_PRODUCTS).contains(&self.products.len()) {
            return Err(wrong("products", "invalid", "Send 1 to 1000 products"));
        }
        check_class(tx.db(), "class", &self.class).await?;
        let known = known_products(tx.db(), &self.products).await?;
        if !self.products.iter().all(|id| known.contains(id)) {
            let message = "One of these products does not exist";
            return Err(wrong("products", "unknown", message));
        }
        let mut ids: Vec<_> = known.into_iter().collect();
        ids.sort_unstable();
        let changed = store::set_class(tx.db(), &self.class, &ids).await?;
        if changed.is_empty() {
            tx.nothing_to_record();
        }
        for product in &changed {
            tx.record(PRODUCT, *product, "changed");
        }
        let changed = u32::try_from(changed.len()).unwrap_or(u32::MAX);
        Ok(ChangedClasses { changed })
    }
}

/// Refuses a typing mistake.
async fn check_class(db: &mut PgConnection, field: &str, class: &str) -> Result<(), CommandError> {
    if class == STANDARD || store::has_class(db, class).await? {
        return Ok(());
    }
    let message = "No country has a rate for this class";
    Err(wrong(field, "unknown", message))
}

fn is_class(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=LONGEST_CLASS).contains(&text.len()) && text.chars().all(is_allowed)
}
