//! The rules for a promotion. No database here.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::Problems;
use ecomminux_kernel::money::{Amount, Currency, Rate};

use crate::calculate::Kind;

const LONGEST_NAME: usize = 100;

/// Of products, and of categories.
const MOST_IDS: usize = 1000;

const MOST_PIECES: u32 = 1000;

/// The year 2200. A later one is a typing mistake.
const LAST_MOMENT: i64 = 7_258_118_400_000_000;

/// Microseconds since 1970.
pub(crate) fn moment(time: SystemTime) -> Option<i64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_micros()).ok()
}

pub(crate) fn time(moment: i64) -> Time {
    Time(UNIX_EPOCH + Duration::from_micros(moment.unsigned_abs()))
}

/// A percentage without its sign, such as `12.5`.
pub(crate) fn percent_text(rate: Rate) -> String {
    rate.to_string().trim_end_matches('%').to_owned()
}

/// What staff can say about a promotion, except its market.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wanted {
    pub(crate) name: String,
    pub(crate) starts_at: Option<Time>,
    pub(crate) ends_at: Option<Time>,
    pub(crate) percent: Option<String>,
    pub(crate) amount: Option<Amount>,
    pub(crate) buy: Option<u32>,
    pub(crate) free: Option<u32>,
    pub(crate) products: Option<Vec<i64>>,
    pub(crate) categories: Option<Vec<i64>>,
    pub(crate) minimum: Option<Amount>,
    pub(crate) most: Option<Amount>,
    pub(crate) combines: Option<bool>,
}

/// The same after the checks, as it is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Terms {
    pub(crate) name: String,
    pub(crate) starts_at: Option<i64>,
    pub(crate) ends_at: Option<i64>,
    pub(crate) kind: Kind,
    /// Sorted, and each once. The same for the categories.
    pub(crate) products: Vec<i64>,
    pub(crate) categories: Vec<i64>,
    pub(crate) minimum: Option<Amount>,
    pub(crate) most: Option<Amount>,
    pub(crate) combines: bool,
}

impl Wanted {
    /// `None` only if there is a problem.
    pub(crate) fn check(self, currency: Currency, problems: &mut Problems) -> Option<Terms> {
        let name = name(&self.name, problems);
        let starts_at = known_time("starts_at", self.starts_at, problems);
        let ends_at = known_time("ends_at", self.ends_at, problems);
        if let (Some(starts_at), Some(ends_at)) = (starts_at, ends_at)
            && ends_at <= starts_at
        {
            problems.add("ends_at", "invalid", "The end must be after the start");
        }
        let kind = self.kind(currency, problems);
        let minimum = money("minimum", self.minimum, currency, problems);
        let most = money("most", self.most, currency, problems);
        if self.amount.is_some() && self.most.is_some() {
            problems.add("most", "not_allowed", "An amount is a limit itself");
        }
        Some(Terms {
            name,
            starts_at,
            ends_at,
            kind: kind?,
            products: ids("products", self.products, problems),
            categories: ids("categories", self.categories, problems),
            minimum,
            most,
            combines: self.combines.unwrap_or(false),
        })
    }

    fn kind(&self, currency: Currency, problems: &mut Problems) -> Option<Kind> {
        let is_pieces = self.buy.is_some() || self.free.is_some();
        let several = "Send only one of percent, amount, and buy with free";
        if self.amount.is_some() && self.percent.is_some() {
            problems.add("amount", "too_many", several);
            return None;
        }
        if is_pieces && (self.amount.is_some() || self.percent.is_some()) {
            problems.add("buy", "too_many", several);
            return None;
        }
        if let Some(percent) = &self.percent {
            let rate = Rate::percent(percent).ok();
            let rate = rate.filter(|rate| (1..=1_000_000).contains(&rate.millionths()));
            if rate.is_none() {
                let message = "Enter more than 0 and up to 100, with at most 4 decimals";
                problems.add("percent", "invalid", message);
            }
            return rate.map(Kind::Percent);
        }
        if self.amount.is_some() {
            return money("amount", self.amount, currency, problems).map(Kind::Amount);
        }
        if !is_pieces {
            let message = "Send one of percent, amount, and buy with free";
            problems.add("percent", "required", message);
            return None;
        }
        let mut pieces = |field, pieces: Option<u32>| {
            let Some(pieces) = pieces else {
                problems.add(field, "required", "Enter how many pieces");
                return None;
            };
            let is_valid = (1..=MOST_PIECES).contains(&pieces);
            problems.check(is_valid, field, "invalid", "Enter 1 to 1000");
            Some(pieces)
        };
        let (buy, free) = (pieces("buy", self.buy), pieces("free", self.free));
        Some(Kind::Pieces {
            buy: buy?,
            free: free?,
        })
    }
}

fn name(name: &str, problems: &mut Problems) -> String {
    let name = name.trim();
    if name.is_empty() {
        problems.add("name", "required", "Enter a name");
    } else if name.chars().count() > LONGEST_NAME {
        problems.add("name", "too_long", "Enter at most 100 characters");
    } else if name.chars().any(char::is_control) {
        problems.add("name", "invalid", "Enter one line of text");
    }
    name.to_owned()
}

fn known_time(field: &str, time: Option<Time>, problems: &mut Problems) -> Option<i64> {
    let time = time?;
    let known = moment(time.0).filter(|moment| *moment < LAST_MOMENT);
    let message = "Enter a time from 1970 to 2199";
    problems.check(known.is_some(), field, "invalid", message);
    known
}

fn money(
    field: &str,
    amount: Option<Amount>,
    currency: Currency,
    problems: &mut Problems,
) -> Option<Amount> {
    let amount = amount?;
    if amount.currency() != currency {
        let message = format!("This market has the currency {currency}");
        problems.add(field, "wrong_currency", message);
    } else if amount.minor() <= 0 {
        problems.add(field, "invalid", "Enter more than zero");
    }
    Some(amount)
}

fn ids(field: &str, ids: Option<Vec<i64>>, problems: &mut Problems) -> Vec<i64> {
    let mut ids = ids.unwrap_or_default();
    let is_valid = ids.len() <= MOST_IDS;
    problems.check(is_valid, field, "too_many", "Send at most 1000 IDs");
    ids.sort_unstable();
    ids.dedup();
    ids
}
