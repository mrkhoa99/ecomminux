//! The rules for a method and an address. No database here.

use std::collections::HashSet;

use ecomminux_kernel::command::Problems;
use ecomminux_kernel::money::{Amount, Currency};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const LONGEST_CODE: usize = 40;
const LONGEST_NAME: usize = 100;
const LONGEST_POSTCODE: usize = 12;
const MOST_POSTCODES: usize = 100;
const MOST_PRICES: usize = 50;
pub(crate) const MOST_GRAMS: u32 = 1_000_000_000;

/// What a method costs up to a weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WeightPrice {
    /// In grams, 1 to 1,000,000,000. Only the last one can be `None`, for any weight.
    pub up_to: Option<u32>,
    pub price: Amount,
}

/// What staff can say about a method, except its market and code.
pub(crate) struct Wanted {
    pub(crate) name: String,
    pub(crate) active: Option<bool>,
    pub(crate) countries: Option<Vec<String>>,
    pub(crate) only_postcodes: Option<Vec<String>>,
    pub(crate) not_postcodes: Option<Vec<String>>,
    pub(crate) free_from: Option<Amount>,
    pub(crate) rates: Vec<WeightPrice>,
}

/// The same after the checks, as it is saved. The lists are sorted. Orders keep it as JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Terms {
    pub(crate) name: String,
    pub(crate) active: bool,
    pub(crate) countries: Vec<String>,
    pub(crate) only_postcodes: Vec<String>,
    pub(crate) not_postcodes: Vec<String>,
    pub(crate) free_from: Option<Amount>,
    pub(crate) rates: Vec<WeightPrice>,
}

impl Wanted {
    /// `countries` are those that the method can have.
    pub(crate) fn check(
        self,
        currency: Currency,
        countries: &[String],
        problems: &mut Problems,
    ) -> Terms {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            problems.add("name", "required", "Enter a name");
        } else if name.chars().count() > LONGEST_NAME {
            problems.add("name", "too_long", "Enter at most 100 characters");
        } else if name.contains(char::is_control) {
            problems.add("name", "invalid", "Enter one line of text");
        }
        let mut wanted = self.countries.unwrap_or_default();
        let mut named = HashSet::new();
        for (place, country) in wanted.iter().enumerate() {
            let field = format!("countries[{place}]");
            if !countries.contains(country) {
                let message = "The market does not sell to this country";
                problems.add(&field, "unknown", message);
            } else if !named.insert(country) {
                problems.add(&field, "repeated", "Name each country once");
            }
        }
        wanted.sort_unstable();
        if let Some(amount) = self.free_from {
            money("free_from", amount, 1, currency, problems);
        }
        check_rates(&self.rates, currency, problems);
        Terms {
            name,
            active: self.active.unwrap_or(false),
            countries: wanted,
            only_postcodes: postcodes("only_postcodes", self.only_postcodes, problems),
            not_postcodes: postcodes("not_postcodes", self.not_postcodes, problems),
            free_from: self.free_from,
            rates: self.rates,
        }
    }
}

fn money(field: &str, amount: Amount, least: i64, currency: Currency, problems: &mut Problems) {
    if amount.currency() != currency {
        let message = "Enter an amount in the currency of the market";
        problems.add(field, "wrong_currency", message);
    } else if amount.minor() < least {
        problems.add(field, "invalid", "This amount is too small");
    }
}

fn check_rates(rates: &[WeightPrice], currency: Currency, problems: &mut Problems) {
    if !(1..=MOST_PRICES).contains(&rates.len()) {
        problems.add("rates", "invalid", "Send 1 to 50 prices");
        return;
    }
    let mut before = 0;
    for (place, rate) in rates.iter().enumerate() {
        let field = format!("rates[{place}].up_to");
        match rate.up_to {
            Some(grams) if grams <= before || grams > MOST_GRAMS => {
                let message = "Enter grams up to 1000000000, and more than in the price before";
                problems.add(&field, "invalid", message);
            }
            Some(grams) => before = grams,
            None if place + 1 < rates.len() => {
                problems.add(
                    &field,
                    "required",
                    "Only the last price can be for any weight",
                );
            }
            None => {}
        }
        let field = format!("rates[{place}].price");
        money(&field, rate.price, 0, currency, problems);
    }
}

fn postcodes(field: &str, wanted: Option<Vec<String>>, problems: &mut Problems) -> Vec<String> {
    let wanted = wanted.unwrap_or_default();
    if wanted.len() > MOST_POSTCODES {
        problems.add(field, "too_many", "Send at most 100");
        return Vec::new();
    }
    let mut all = Vec::new();
    for (place, text) in wanted.iter().enumerate() {
        match postcode(text) {
            Some(postcode) => all.push(postcode),
            None => {
                let field = format!("{field}[{place}]");
                problems.add(&field, "invalid", "Enter 1 to 12 letters and digits");
            }
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// In large letters without spaces and hyphens. `None` if it is not one.
pub(crate) fn postcode(text: &str) -> Option<String> {
    let kept = text.chars().filter(|c| !matches!(c, ' ' | '-'));
    let postcode: String = kept.map(|c| c.to_ascii_uppercase()).collect();
    let is_valid = (1..=LONGEST_POSTCODE).contains(&postcode.len())
        && postcode.chars().all(|c| c.is_ascii_alphanumeric());
    is_valid.then_some(postcode)
}

/// Can this be a postcode? Spaces and hyphens do not matter.
pub fn is_postcode(text: &str) -> bool {
    postcode(text).is_some()
}

/// Can this be the code of a method: 1 to 40 lowercase letters, digits or underscores?
pub fn is_code(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=LONGEST_CODE).contains(&text.len()) && text.chars().all(is_allowed)
}
