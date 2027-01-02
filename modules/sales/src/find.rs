//! Finds orders by what staff know of them, and adds them up. Nothing is prepared before: each answer comes from the orders of now.

use std::collections::BTreeMap;

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::money::{Amount, Currency};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::number;
use crate::store::{self, OrderSummary, State};

/// The most days for sums, a whole year.
const MOST_DAYS: u64 = 366;
const MOST_LINES: u16 = 1000;
const USUAL_LINES: u16 = 100;

/// Which orders. Everything that is not `None` must fit.
#[derive(Default)]
pub(crate) struct Wanted {
    pub(crate) guest: Option<u8>,
    pub(crate) state: Option<State>,
    pub(crate) from: Option<String>,
    pub(crate) until: Option<String>,
    /// As it is saved.
    pub(crate) number: Option<String>,
    pub(crate) email: Option<String>,
    pub(crate) customer: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Filter {
    /// 1 for guests, 0 for customers.
    #[schemars(range(max = 1))]
    guest: Option<u8>,
    /// Only the orders in this state.
    state: Option<State>,
    /// The first day, such as `2026-12-01`. It is the day that the order shows, in its own time zone.
    #[schemars(extend("format" = "date"))]
    from: Option<String>,
    /// The last day, which counts too.
    #[schemars(extend("format" = "date"))]
    until: Option<String>,
    /// A complete number of an order, or a complete email address.
    find: Option<String>,
    /// The ID of a customer. Unlike the email address, it finds only what this account has ordered, also before a change of the address.
    customer: Option<i64>,
}

/// The number of a day, to compare it. A text that is not a day adds a problem.
fn day(text: Option<&str>, field: &str, problems: &mut Problems) -> Option<u64> {
    let text = text?;
    let begin = humantime::parse_rfc3339(&format!("{text}T00:00:00Z")).ok();
    let since = begin.and_then(|begin| begin.duration_since(std::time::UNIX_EPOCH).ok());
    if since.is_none() {
        problems.add(field, "invalid", "Use a day such as 2026-12-31");
    }
    Some(since?.as_secs() / 86_400)
}

/// Both days, if there are any. The first one must not be after the last one.
fn check_days(from: Option<&str>, until: Option<&str>, problems: &mut Problems) -> Option<u64> {
    let from = day(from, "from", problems);
    let until = day(until, "until", problems);
    let days = until?.checked_sub(from?);
    if days.is_none() {
        problems.add("until", "invalid", "It must not be before the first day");
    }
    Some(days? + 1)
}

fn refuse_if_any(problems: Problems) -> Result<(), CommandError> {
    if problems.iter().next().is_some() {
        return Err(CommandError::Invalid(problems));
    }
    Ok(())
}

pub(crate) async fn list_orders(
    read: Read<Filter>,
    page: PageRequest,
) -> Result<Page<OrderSummary>, CommandError> {
    let input = read.input;
    let mut problems = Problems::default();
    let is_known = input.guest.is_none_or(|guest| guest <= 1);
    let message = "Use 1 for guests, or 0 for customers";
    problems.check(is_known, "guest", "invalid", message);
    check_days(input.from.as_deref(), input.until.as_deref(), &mut problems);
    refuse_if_any(problems)?;
    let find = input.find.as_deref().map(str::trim);
    let find = find.filter(|find| !find.is_empty());
    let (email, number) = match find {
        Some(find) if find.contains('@') => (Some(find.to_owned()), None),
        find => (None, find.map(number::read)),
    };
    let wanted = Wanted {
        guest: input.guest,
        state: input.state,
        from: input.from,
        until: input.until,
        number,
        email,
        customer: input.customer,
    };
    let (before, limit) = (page.after()?, page.one_more());
    let found = store::newest(read.database.read(), before, &wanted, limit).await?;
    Ok(Page::new(found, &page, |order| order.id))
}

/// What the lines of the sums have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Day,
    Week,
    Month,
    State,
    Channel,
    Country,
    Guest,
    Product,
}

impl Group {
    const ALL: [(&'static str, Self); 8] = [
        ("day", Self::Day),
        ("week", Self::Week),
        ("month", Self::Month),
        ("state", Self::State),
        ("channel", Self::Channel),
        ("country", Self::Country),
        ("guest", Self::Guest),
        ("product", Self::Product),
    ];

    fn find(word: &str) -> Option<Self> {
        let found = Self::ALL.iter().find(|(name, _)| *name == word);
        found.map(|(_, group)| *group)
    }

    pub(crate) fn word(self) -> &'static str {
        let found = Self::ALL.iter().find(|(_, group)| *group == self);
        found.map_or("", |(name, _)| name)
    }

    /// Lines of a time come in its order, and all others with the largest sum first.
    pub(crate) const fn is_time(self) -> bool {
        matches!(self, Self::Day | Self::Week | Self::Month)
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Question {
    /// The first day, such as `2026-12-01`. It is the day that the order shows, in its own time zone.
    #[schemars(extend("format" = "date"))]
    from: String,
    /// The last day, which counts too. At most 366 days.
    #[schemars(extend("format" = "date"))]
    until: String,
    /// Without it, only confirmed orders count, or all of them with `by=state`.
    state: Option<State>,
    /// One or two of `day`, `week`, `month`, `state`, `channel`, `country`, `guest` and `product`, with a comma. A week has the
    /// date of its Monday.
    #[schemars(extend("pattern" = pattern_of_groups()))]
    by: Option<String>,
    /// 1 to 1000 lines, and 100 without it.
    #[schemars(range(min = 1, max = MOST_LINES), extend("default" = USUAL_LINES))]
    limit: Option<u16>,
}

/// Orders added up. Money that was given back is not subtracted.
#[derive(Serialize, JsonSchema)]
pub(crate) struct Sums {
    /// In the order of the currency, then of the time, then the largest first.
    pub(crate) lines: Vec<Sum>,
    /// There are more lines than `limit`.
    more: bool,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Sum {
    pub(crate) currency: Currency,
    /// What the orders of this line have in common, such as `{"week": "2026-12-28", "product": "7"}`.
    pub(crate) by: BTreeMap<&'static str, String>,
    /// Of the product, from the newest order. Only with `product`.
    pub(crate) name: Option<String>,
    pub(crate) orders: u32,
    /// Only with `product`.
    pub(crate) quantity: Option<u32>,
    /// What the buyers pay. With `product`, only what its lines cost after discounts.
    pub(crate) total: Amount,
}

/// For programs that read the description of the API: one or two words with a comma.
fn pattern_of_groups() -> String {
    let words = Group::ALL.map(|(word, _)| word).join("|");
    format!("^({words})(,({words}))?$")
}

fn groups(by: Option<&str>, problems: &mut Problems) -> Vec<Group> {
    let Some(by) = by else { return Vec::new() };
    let found: Vec<_> = by.split(',').filter_map(Group::find).collect();
    let is_right = match found[..] {
        [_] => !by.contains(','),
        [one, other] => one != other && by.matches(',').count() == 1,
        _ => false,
    };
    let message = "Use one or two of day, week, month, state, channel, country, guest and product";
    problems.check(is_right, "by", "invalid", message);
    found
}

pub(crate) async fn sums(read: Read<Question>) -> Result<Sums, CommandError> {
    let input = read.input;
    let mut problems = Problems::default();
    let days = check_days(Some(&input.from), Some(&input.until), &mut problems);
    let is_short = days.is_none_or(|days| days <= MOST_DAYS);
    problems.check(is_short, "until", "too_long", "Ask for at most 366 days");
    let by = groups(input.by.as_deref(), &mut problems);
    let limit = input.limit.unwrap_or(USUAL_LINES);
    let is_allowed = (1..=MOST_LINES).contains(&limit);
    problems.check(is_allowed, "limit", "invalid", "Use 1 to 1000");
    refuse_if_any(problems)?;
    let all = by.contains(&Group::State);
    let wanted = Wanted {
        state: input.state.or((!all).then_some(State::Confirmed)),
        from: Some(input.from),
        until: Some(input.until),
        ..Wanted::default()
    };
    let one_more = i64::from(limit) + 1;
    let mut lines = store::sums(read.database.read(), &wanted, &by, one_more).await?;
    let more = lines.len() > usize::from(limit);
    lines.truncate(usize::from(limit));
    Ok(Sums { lines, more })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that reads the description knows all groups, and no others.
    #[test]
    fn the_pattern_has_all_groups() {
        let pattern = pattern_of_groups();
        let words = "day|week|month|state|channel|country|guest|product";
        assert_eq!(pattern, format!("^({words})(,({words}))?$"));
        for (word, _) in Group::ALL {
            let mut problems = Problems::default();
            assert_eq!(groups(Some(word), &mut problems).len(), 1);
            assert!(refuse_if_any(problems).is_ok(), "{word}");
        }
    }
}
