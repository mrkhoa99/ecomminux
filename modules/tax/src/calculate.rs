//! The calculation. No database here.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::SystemTime;

use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rate, Rounding};

use crate::taxes::Address;

/// The class of every product without another one.
pub const STANDARD: &str = "standard";

/// A rate of a country.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ClassRate {
    pub(crate) class: String,
    /// `None` for always.
    pub(crate) starts_at: Option<SystemTime>,
    pub(crate) rate: Rate,
}

/// What must be taxed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Taxable {
    pub market: i64,
    pub currency: Currency,
    /// If so, the tax is inside of each value. Otherwise, it comes on top.
    pub prices_include_tax: bool,
    /// The country is as the caller gave it. Perhaps nobody has set its rates.
    pub address: Address,
    /// The rates of this moment count.
    pub at: SystemTime,
    pub lines: Vec<TaxableLine>,
    /// `None` if nothing is shipped.
    pub shipping: Option<Amount>,
    /// `None` if shipping has the rates of the goods, in proportion to their value.
    pub shipping_class: Option<String>,
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TaxableLine {
    pub variant: i64,
    pub product: i64,
    /// Such as `standard` or `books`.
    pub class: String,
    /// What the whole line costs. It is not below zero.
    pub value: Amount,
}

/// A value with one rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub rate: Rate,
    /// As it was asked, so with the tax if prices include it.
    pub value: Amount,
    pub tax: Amount,
}

/// What a calculation gives back.
#[derive(Clone, Debug, Default)]
pub struct Taxed {
    /// One for each line, in the same order.
    pub lines: Vec<Part>,
    /// Their values add up to the shipping. Empty if nothing is shipped.
    pub shipping: Vec<Part>,
}

/// The rate of a class: the one that began last. Without one, it is the standard rate.
fn rate_of(rates: &[ClassRate], class: &str, at: SystemTime) -> Option<Rate> {
    let of = |class: &str| {
        let own = rates.iter().filter(|one| one.class == class);
        let begun = own.filter(|one| one.starts_at.is_none_or(|start| start <= at));
        begun.max_by_key(|one| one.starts_at).map(|one| one.rate)
    };
    of(class).or_else(|| of(STANDARD))
}

/// `Ok(None)` if there is no rate, which the checks of the rates make impossible.
pub(crate) fn calculate(asked: &Taxable, rates: &[ClassRate]) -> Result<Option<Taxed>, MoneyError> {
    let zero = Amount::zero(asked.currency);
    let untaxed = |rate, value| Part {
        rate,
        value,
        tax: zero,
    };
    let lines = asked.lines.iter().map(|line| {
        let rate = rate_of(rates, &line.class, asked.at)?;
        Some(untaxed(rate, line.value))
    });
    let Some(mut lines) = lines.collect::<Option<Vec<_>>>() else {
        return Ok(None);
    };
    let mut shipping = Vec::new();
    if let Some(value) = asked.shipping {
        let class = asked.shipping_class.as_deref();
        let shares = if class.is_none() {
            split_like(value, &lines)?
        } else {
            Vec::new()
        };
        if shares.is_empty() {
            let Some(rate) = rate_of(rates, class.unwrap_or(STANDARD), asked.at) else {
                return Ok(None);
            };
            shipping.push(untaxed(rate, value));
        } else {
            shipping.extend(shares.into_iter().map(|(rate, value)| untaxed(rate, value)));
        }
    }
    let mut by_rate: BTreeMap<Rate, Vec<&mut Part>> = BTreeMap::new();
    for part in lines.iter_mut().chain(&mut shipping) {
        by_rate.entry(part.rate).or_default().push(part);
    }
    for (rate, parts) in by_rate {
        let value = Amount::sum(asked.currency, parts.iter().map(|part| part.value))?;
        let rounding = Rounding::HalfAwayFromZero;
        let tax = if asked.prices_include_tax {
            value.percentage_inside(rate, rounding)?
        } else {
            value.percentage(rate, rounding)?
        };
        if tax == zero {
            continue;
        }
        // The value is above zero, because there is a tax.
        let weights: Vec<_> = parts.iter().map(|part| weight(part.value)).collect();
        for (part, tax) in parts.into_iter().zip(tax.split_by(&weights)?) {
            part.tax = tax;
        }
    }
    Ok(Some(Taxed { lines, shipping }))
}

/// Splits shipping over the rates of the goods by their value, the highest rate first. Empty if the goods cost nothing.
fn split_like(shipping: Amount, goods: &[Part]) -> Result<Vec<(Rate, Amount)>, MoneyError> {
    let mut by_rate: BTreeMap<Reverse<Rate>, Vec<Amount>> = BTreeMap::new();
    for part in goods.iter().filter(|part| part.value.minor() > 0) {
        let values = by_rate.entry(Reverse(part.rate)).or_default();
        values.push(part.value);
    }
    if by_rate.is_empty() {
        return Ok(Vec::new());
    }
    let mut weights = Vec::new();
    for values in by_rate.values() {
        let value = Amount::sum(shipping.currency(), values.iter().copied())?;
        weights.push(weight(value));
    }
    let rates = by_rate.keys().map(|rate| rate.0);
    Ok(rates.zip(shipping.split_by(&weights)?).collect())
}

/// Values are never below zero here.
fn weight(value: Amount) -> u64 {
    value.minor().unsigned_abs()
}
