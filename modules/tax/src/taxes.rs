//! The tax of an order: the question, the service, and the sums.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::time::{Duration, SystemTime};

use catalog::api::{delivery_kinds, markets, variants};
use ecomminux_kernel::command::{CommandError, Database, Problems, Temporary};
use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rate};
use ecomminux_kernel::service::Service;
use schemars::JsonSchema;
use serde::{Serialize, Serializer};

use crate::calculate::{Part, STANDARD, Taxable, TaxableLine, Taxed, calculate};
use crate::record::TaxRecord;
use crate::store;

/// How long a replacement may take. A buyer does not wait longer.
const WITHIN: Duration = Duration::from_secs(5);

/// Where the goods go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    /// Such as `FR`.
    pub country: String,
    /// As the buyer has entered it. This module does not use it, but a replacement can.
    pub postcode: Option<String>,
}

/// What the tax is asked for.
#[derive(Clone, Debug)]
pub struct Order {
    pub market: i64,
    pub address: Address,
    pub lines: Vec<TaxLine>,
    /// What shipping costs, as the shop shows it. `None` if nothing is shipped.
    pub shipping: Option<Amount>,
    /// The moment that counts. `None` means now.
    pub at: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaxLine {
    pub variant: i64,
    /// What the whole line costs after discounts, as the shop shows it: with tax if the prices of the market include it.
    /// It is in the currency of the market, and not below zero.
    pub value: Amount,
}

/// The future of [`TaxCalculation::tax`].
pub type Answering<'a> = Pin<Box<dyn Future<Output = Result<Taxed, CommandError>> + Send + 'a>>;

/// Calculates the tax of an order.
pub trait TaxCalculation: Send + Sync {
    /// It never runs inside the transaction of a command, so it may ask a company. After 5 seconds, it is stopped, and the
    /// caller can try again.
    ///
    /// Rates and taxes are not below zero. If prices include tax, a tax is not more than its value.
    fn tax<'a>(&'a self, database: &'a Database, asked: &'a Taxable) -> Answering<'a>;
}

/// Another module can replace the calculation, for example to ask a tax company.
pub const CALCULATION: Service<dyn TaxCalculation> = Service::new(
    "tax.calculation",
    "Calculates the tax of the lines and the shipping of an order",
);

/// The calculation of this module, with the rates of the shop.
pub struct OwnTax;

impl TaxCalculation for OwnTax {
    fn tax<'a>(&'a self, database: &'a Database, asked: &'a Taxable) -> Answering<'a> {
        Box::pin(async move {
            let found = store::country(database.read(), &asked.address.country).await?;
            let taxed = match found {
                Some(country) => calculate(asked, &country.rates).map_err(|_| too_large())?,
                None => None,
            };
            taxed.ok_or_else(|| {
                let message = "Nobody has set the tax rates of this country";
                wrong("country", "no_tax_rates", message)
            })
        })
    }
}

/// `net` is without tax, and `gross` with it. The buyer pays `gross`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Sums {
    pub net: Amount,
    pub tax: Amount,
    pub gross: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct LineTax {
    pub variant: i64,
    #[serde(rename = "percent", serialize_with = "as_percent")]
    #[schemars(with = "String")]
    pub rate: Rate,
    #[serde(flatten)]
    pub sums: Sums,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct RateTax {
    #[serde(rename = "percent", serialize_with = "as_percent")]
    #[schemars(with = "String")]
    pub rate: Rate,
    #[serde(flatten)]
    pub sums: Sums,
}

/// The tax of an order. The lines and shipping add up to the rates, and the rates to the sums, all to the cent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct OrderTax {
    pub prices_include_tax: bool,
    /// In the order of the question.
    pub lines: Vec<LineTax>,
    pub shipping: Option<Sums>,
    /// The highest first.
    pub rates: Vec<RateTax>,
    #[serde(flatten)]
    pub sums: Sums,
    /// The facts, for an order.
    #[serde(skip)]
    pub record: TaxRecord,
}

/// Without the sign, such as `5.5`.
pub(crate) fn percent(rate: Rate) -> String {
    rate.to_string().trim_end_matches('%').to_owned()
}

fn as_percent<S: Serializer>(rate: &Rate, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&percent(*rate))
}

pub(crate) fn wrong(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

pub(crate) fn too_large() -> CommandError {
    wrong("lines", "too_large", "The value of the lines is too large")
}

pub(crate) async fn find(database: &Database, order: &Order) -> Result<OrderTax, CommandError> {
    let asked = prepare(database, order).await?;
    let service = CALCULATION.get(database.services())?;
    let taxed = tokio::time::timeout(WITHIN, service.tax(database, &asked));
    let taxed = taxed.await.unwrap_or_else(|_| {
        tracing::warn!("the tax calculation took too long");
        Err(CommandError::Temporary(Temporary::TimeLimit))
    })?;
    if let Some(problem) = mistake(&taxed, &asked) {
        tracing::error!(
            problem,
            "the answer of the service tax.calculation is wrong"
        );
        return Err(CommandError::internal("the tax is wrong"));
    }
    let is_own = CALCULATION.replacement(database.services())?.is_none();
    let record = TaxRecord::new(&asked, &taxed, is_own);
    add_up(&asked, &taxed, record).map_err(|_| too_large())
}

/// Checks the question, and finds the classes.
async fn prepare(database: &Database, order: &Order) -> Result<Taxable, CommandError> {
    let db = database.read();
    let all = markets(db).await?;
    let market = all.iter().find(|market| market.id == order.market);
    let currency = market.ok_or(CommandError::NotFound("market"))?.currency;
    let settings = store::market(db, order.market).await?;
    let (_, settings) = settings.ok_or_else(|| {
        let message = "Nobody has set whether the prices of this market include tax";
        wrong("market", "no_tax_settings", message)
    })?;
    let values = order.lines.iter().map(|line| line.value);
    for value in values.chain(order.shipping) {
        if value.currency() != currency {
            let text = "a value is not in the currency of the market";
            return Err(CommandError::internal(text));
        }
        if value.minor() < 0 {
            return Err(CommandError::internal("a value is below zero"));
        }
    }
    let ids: Vec<_> = order.lines.iter().map(|line| line.variant).collect();
    let kinds = delivery_kinds(database.hooks())?;
    let known = variants(db, &kinds, &ids).await?;
    let products: HashMap<_, _> = known.iter().map(|one| (one.id, one.product_id)).collect();
    let ids: Vec<_> = products.values().copied().collect();
    let classes: HashMap<_, _> = store::classes(db, &ids).await?.into_iter().collect();
    let mut lines = Vec::new();
    for line in &order.lines {
        let Some(product) = products.get(&line.variant).copied() else {
            let message = "One of these variants does not exist";
            return Err(wrong("lines", "unknown", message));
        };
        let class = classes.get(&product).map_or(STANDARD, String::as_str);
        lines.push(TaxableLine {
            variant: line.variant,
            product,
            class: class.to_owned(),
            value: line.value,
        });
    }
    Ok(Taxable {
        market: order.market,
        currency,
        prices_include_tax: settings.prices_include_tax,
        address: order.address.clone(),
        at: order.at.unwrap_or_else(SystemTime::now),
        lines,
        shipping: order.shipping,
        shipping_class: settings.shipping_class,
    })
}

/// What is wrong with the answer of a replacement.
fn mistake(taxed: &Taxed, asked: &Taxable) -> Option<&'static str> {
    if taxed.lines.len() != asked.lines.len() {
        return Some("not one part for each line");
    }
    let mut lines = taxed.lines.iter().zip(&asked.lines);
    if lines.any(|(part, line)| part.value != line.value) {
        return Some("another value of a line");
    }
    let wrong_part = taxed.lines.iter().chain(&taxed.shipping).find_map(|part| {
        if part.tax.currency() != asked.currency || part.value.currency() != asked.currency {
            Some("another currency")
        } else if part.rate.millionths() < 0 {
            Some("a rate below zero")
        } else if part.tax.minor() < 0 || part.value.minor() < 0 {
            Some("an amount below zero")
        } else if asked.prices_include_tax && part.tax.minor() > part.value.minor() {
            Some("more tax than the value")
        } else {
            None
        }
    });
    if wrong_part.is_some() {
        return wrong_part;
    }
    let shipping = taxed.shipping.iter().map(|part| part.value);
    let is_shipping = match asked.shipping {
        None => taxed.shipping.is_empty(),
        Some(value) => Amount::sum(asked.currency, shipping) == Ok(value),
    };
    (!is_shipping).then_some("another value of the shipping")
}

pub(crate) fn add_up(
    asked: &Taxable,
    taxed: &Taxed,
    record: TaxRecord,
) -> Result<OrderTax, MoneyError> {
    let sums = |parts: &[&Part]| sums(asked.currency, asked.prices_include_tax, parts);
    let mut lines = Vec::new();
    for (line, part) in asked.lines.iter().zip(&taxed.lines) {
        lines.push(LineTax {
            variant: line.variant,
            rate: part.rate,
            sums: sums(&[part])?,
        });
    }
    let shipping: Vec<_> = taxed.shipping.iter().collect();
    let shipping = asked.shipping.map(|_| sums(&shipping)).transpose()?;
    let all: Vec<_> = taxed.lines.iter().chain(&taxed.shipping).collect();
    let mut by_rate: BTreeMap<Reverse<Rate>, Vec<&Part>> = BTreeMap::new();
    for part in &all {
        by_rate.entry(Reverse(part.rate)).or_default().push(part);
    }
    let mut rates = Vec::new();
    for (Reverse(rate), parts) in by_rate {
        let sums = sums(&parts)?;
        rates.push(RateTax { rate, sums });
    }
    Ok(OrderTax {
        prices_include_tax: asked.prices_include_tax,
        lines,
        shipping,
        rates,
        sums: sums(&all)?,
        record,
    })
}

fn sums(currency: Currency, include_tax: bool, parts: &[&Part]) -> Result<Sums, MoneyError> {
    let value = Amount::sum(currency, parts.iter().map(|part| part.value))?;
    let tax = Amount::sum(currency, parts.iter().map(|part| part.tax))?;
    let (net, gross) = if include_tax {
        (value.subtract(tax)?, value)
    } else {
        (value, value.add(tax)?)
    };
    Ok(Sums { net, tax, gross })
}
