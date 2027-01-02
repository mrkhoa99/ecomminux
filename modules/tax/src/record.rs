//! The facts behind the tax of an order. An order keeps them, so that it can be calculated again.

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, Currency, Rate};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::calculate::{ClassRate, Part, STANDARD, Taxable, TaxableLine, Taxed, calculate};
use crate::taxes::{Address, OrderTax, add_up, too_large};

/// Orders keep this for ever, so it must always be possible to read an old one. See the samples in the tests of the checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaxRecord {
    prices_include_tax: bool,
    country: String,
    #[schemars(extend("x-personal" = true))]
    postcode: Option<String>,
    at: Time,
    lines: Vec<KeptLine>,
    shipping_class: Option<String>,
    source: Kept,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "KeptTaxLine")]
struct KeptLine {
    variant: i64,
    product: i64,
    class: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "KeptTax")]
enum Kept {
    /// The rates of the shop that counted at that moment.
    Rates(Vec<KeptRate>),
    /// What another module has answered. It cannot be calculated here.
    Answer {
        lines: Vec<KeptPart>,
        shipping: Vec<KeptPart>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct KeptRate {
    class: String,
    /// 200,000 is 20%.
    millionths: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct KeptPart {
    millionths: i64,
    value: Amount,
    tax: Amount,
}

/// The rate of each class. A class without its own rate has the standard one here.
fn rates(asked: &Taxable, taxed: &Taxed) -> Vec<KeptRate> {
    let of_lines = asked.lines.iter().zip(&taxed.lines);
    let mut used: Vec<_> = of_lines
        .map(|(line, part)| (line.class.as_str(), part.rate))
        .collect();
    // Shipping is split over the rates of the goods, except in these cases.
    let goods_are_free = asked.lines.iter().all(|line| line.value.minor() == 0);
    if let Some(part) = taxed.shipping.first()
        && (asked.shipping_class.is_some() || goods_are_free)
    {
        let class = asked.shipping_class.as_deref().unwrap_or(STANDARD);
        used.push((class, part.rate));
    }
    used.sort_unstable();
    used.dedup();
    let kept = used.into_iter().map(|(class, rate)| KeptRate {
        class: class.to_owned(),
        millionths: rate.millionths(),
    });
    kept.collect()
}

impl TaxRecord {
    /// `is_own` if the tax was calculated here, and not by another module.
    pub(crate) fn new(asked: &Taxable, taxed: &Taxed, is_own: bool) -> Self {
        let lines = asked.lines.iter().map(|line| KeptLine {
            variant: line.variant,
            product: line.product,
            class: line.class.clone(),
        });
        let part = |part: &Part| KeptPart {
            millionths: part.rate.millionths(),
            value: part.value,
            tax: part.tax,
        };
        Self {
            prices_include_tax: asked.prices_include_tax,
            country: asked.address.country.clone(),
            postcode: asked.address.postcode.clone(),
            at: Time(asked.at),
            lines: lines.collect(),
            shipping_class: asked.shipping_class.clone(),
            source: if is_own {
                Kept::Rates(rates(asked, taxed))
            } else {
                Kept::Answer {
                    lines: taxed.lines.iter().map(part).collect(),
                    shipping: taxed.shipping.iter().map(part).collect(),
                }
            },
        }
    }

    /// The tax, with nothing but these facts. `values` is what each line costs after discounts.
    pub fn again(
        &self,
        market: i64,
        currency: Currency,
        values: &[Amount],
        shipping: Option<Amount>,
    ) -> Result<OrderTax, CommandError> {
        if values.len() != self.lines.len() {
            return Err(CommandError::internal("a kept tax: other lines"));
        }
        let lines = self.lines.iter().zip(values);
        let lines = lines.map(|(line, value)| TaxableLine {
            variant: line.variant,
            product: line.product,
            class: line.class.clone(),
            value: *value,
        });
        let asked = Taxable {
            market,
            currency,
            prices_include_tax: self.prices_include_tax,
            address: Address {
                country: self.country.clone(),
                postcode: self.postcode.clone(),
            },
            at: self.at.0,
            lines: lines.collect(),
            shipping,
            shipping_class: self.shipping_class.clone(),
        };
        let taxed = match &self.source {
            Kept::Rates(kept) => {
                let rates = kept.iter().map(|kept| ClassRate {
                    class: kept.class.clone(),
                    starts_at: None,
                    rate: Rate::from_millionths(kept.millionths),
                });
                let rates: Vec<_> = rates.collect();
                let taxed = calculate(&asked, &rates).map_err(|_| too_large())?;
                taxed.ok_or_else(|| CommandError::internal("a kept tax: no rate"))?
            }
            Kept::Answer { lines, shipping } => {
                let part = |kept: &KeptPart| Part {
                    rate: Rate::from_millionths(kept.millionths),
                    value: kept.value,
                    tax: kept.tax,
                };
                Taxed {
                    lines: lines.iter().map(part).collect(),
                    shipping: shipping.iter().map(part).collect(),
                }
            }
        };
        add_up(&asked, &taxed, self.clone()).map_err(|_| too_large())
    }
}
