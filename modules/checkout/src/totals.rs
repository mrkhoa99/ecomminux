//! What a cart costs with everything. Nothing is rounded here. The promotions and the tax give parts that add up already.

use std::collections::HashMap;

use cart::api::{LineProblem, look};
use catalog::api::{ChannelCode, markets, open_channel};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::{Amount, MoneyError};
use pricing::api::buyer_group;
use promotion::api::{CodeNotUsed, DiscountRecord, discounts};
use schemars::JsonSchema;
use serde::Serialize;
use shipping::api::{
    Address as ShippingAddress, Goods, Offer, Rate, ShippingRecord, shipping_rates,
};
use tax::api::{Address as TaxAddress, Order, OrderTax, RateTax, TaxLine, TaxRecord, taxes};

use crate::record::Calculation;
use crate::store::{self, Choice};

/// What a cart costs now. The buyer pays `total`.
///
/// It is `goods` less `discount` plus `shipping`, and plus `tax` if prices do not include it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Totals {
    /// In the order of the cart.
    pub lines: Vec<LineTotals>,
    /// In the order in which they were taken off.
    pub discounts: Vec<AppliedDiscount>,
    /// In the order in which the buyer entered them.
    pub codes: Vec<Code>,
    /// As the buyer entered it.
    pub address: Option<Destination>,
    /// `None` if nobody knows yet, because there is no address or nothing to send.
    pub shipping_needed: Option<bool>,
    /// Those that fit, the cheapest first.
    pub shipping_methods: Vec<Rate>,
    /// The code that the buyer has chosen. It counts only if it is one of `shipping_methods`.
    pub shipping_method: Option<String>,
    /// All lines that count, before discounts.
    pub goods: Amount,
    pub discount: Amount,
    /// `None` until a method that fits is chosen, or if nothing is shipped.
    pub shipping: Option<Amount>,
    /// `None` until everything is known. The same for the total.
    pub tax: Option<Amount>,
    pub total: Option<Amount>,
    pub prices_include_tax: Option<bool>,
    /// For each rate, the highest first.
    pub taxes: Vec<RateTax>,
    /// What an order still needs. It is possible if this is empty.
    pub missing: Vec<Missing>,
    /// The facts behind the total, for an order. Never for buyers.
    #[serde(skip)]
    pub calculation: Option<Calculation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct LineTotals {
    pub variant: i64,
    /// `None` if the channel does not offer the variant now.
    pub product: Option<i64>,
    pub sku: Option<String>,
    pub quantity: u32,
    /// Why it cannot be bought now.
    pub problem: Option<LineProblem>,
    /// Only if there are fewer than the buyer wants.
    pub available: Option<u32>,
    /// Before discounts. `None` if the line does not count, because it is not for sale or has no price.
    pub total: Option<Amount>,
    pub discount: Option<Amount>,
    pub tax: Option<Amount>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct AppliedDiscount {
    pub name: String,
    /// `None` if it is for everybody.
    pub code: Option<String>,
    /// The ID of the code, for an order. Buyers do not need it.
    #[serde(skip)]
    pub coupon: Option<i64>,
    pub amount: Amount,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Code {
    pub code: String,
    /// `None` if it counts.
    pub reason: Option<CodeNotUsed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Destination {
    pub country: String,
    #[schemars(extend("x-personal" = true))]
    pub postcode: Option<String>,
}

/// What an order still needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Missing {
    /// The cart is empty.
    NoLines,
    /// A line cannot be bought now.
    Lines,
    /// There is no country, or the market does not have it any more.
    Address,
    /// No method fits, and one of them needs a postcode.
    Postcode,
    /// Nothing is sent to this address.
    NoShipping,
    /// None is chosen, or the chosen one does not fit.
    ShippingMethod,
    /// The shop has no tax rates for the country, or no settings. Only staff can change that.
    Tax,
}

impl Missing {
    /// Such as `no_lines`, the same as in JSON.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoLines => "no_lines",
            Self::Lines => "lines",
            Self::Address => "address",
            Self::Postcode => "postcode",
            Self::NoShipping => "no_shipping",
            Self::ShippingMethod => "shipping_method",
            Self::Tax => "tax",
        }
    }
}

/// A line that counts.
struct Counted {
    /// The place in the cart.
    place: usize,
    variant: i64,
    quantity: u32,
    /// What it costs after discounts, as the shop shows it.
    value: Amount,
}

pub(crate) async fn find(
    database: &Database,
    caller: &Caller,
    channel: &ChannelCode,
) -> Result<Totals, CommandError> {
    let channel = open_channel(database, channel, None).await?;
    let owner = caller.to_string();
    let choice = store::find(database.read(), &owner, channel.id).await?;
    let choice = choice.unwrap_or_default();
    let cart = look(database, caller, &channel).await?;
    let lines = cart.lines.into_iter().map(|line| LineTotals {
        variant: line.variant,
        product: line.product,
        sku: line.sku,
        quantity: line.quantity,
        problem: line.problem,
        available: line.available,
        total: None,
        discount: None,
        tax: None,
    });
    let mut totals = Totals {
        lines: lines.collect(),
        discounts: Vec::new(),
        codes: Vec::new(),
        address: choice.country.clone().map(|country| Destination {
            country,
            postcode: choice.postcode.clone(),
        }),
        shipping_needed: None,
        shipping_methods: Vec::new(),
        shipping_method: choice.method.clone(),
        goods: Amount::zero(channel.currency),
        discount: Amount::zero(channel.currency),
        shipping: None,
        tax: None,
        total: None,
        prices_include_tax: None,
        taxes: Vec::new(),
        missing: Vec::new(),
        calculation: None,
    };
    let group = buyer_group(database, caller).await?;
    let (counted, discounts) = totals
        .count(database, (channel.market, group), &choice)
        .await?;
    if totals.lines.is_empty() {
        totals.missing.push(Missing::NoLines);
    } else if totals.lines.iter().any(|line| line.problem.is_some()) {
        totals.missing.push(Missing::Lines);
    }
    let all = markets(database.read()).await?;
    let market = all.iter().find(|market| market.id == channel.market);
    let is_known =
        |to: &&Destination| market.is_some_and(|market| market.countries.contains(&to.country));
    let Some(to) = totals.address.as_ref().filter(is_known).cloned() else {
        totals.missing.push(Missing::Address);
        return Ok(totals);
    };
    if counted.is_empty() {
        return Ok(totals);
    }
    let market = channel.market;
    let (is_ready, shipping) = totals.ship(database, market, &counted, &to).await?;
    if is_ready && let Some(tax) = totals.tax(database, market, &counted, &to).await? {
        let facts = Calculation::new(market, channel.currency, discounts, shipping, tax);
        totals.calculation = Some(facts);
    }
    Ok(totals)
}

impl Totals {
    /// Fills in the goods and the discounts. All money of the lines comes from here, because the cart has asked for the prices a moment
    /// before, and they can be others now.
    async fn count(
        &mut self,
        database: &Database,
        (market, group): (i64, Option<i64>),
        choice: &Choice,
    ) -> Result<(Vec<Counted>, DiscountRecord), CommandError> {
        let is_counted =
            |line: &LineTotals| matches!(line.problem, None | Some(LineProblem::NotEnough));
        let places = (0..self.lines.len()).filter(|place| is_counted(&self.lines[*place]));
        let places: Vec<_> = places.collect();
        let asked = places.iter().map(|place| &self.lines[*place]);
        let asked: Vec<_> = asked.map(|line| (line.variant, line.quantity)).collect();
        let codes: Vec<_> = choice.codes.iter().map(String::as_str).collect();
        let found = discounts(database, market, group, &asked, &codes, None).await?;
        let mut counted = Vec::new();
        for (place, found) in places.into_iter().zip(found.lines) {
            let line = &mut self.lines[place];
            let Some((total, discount)) = found.total.zip(found.discount) else {
                line.problem = Some(LineProblem::NoPrice);
                line.available = None;
                continue;
            };
            line.total = Some(total);
            line.discount = Some(discount);
            counted.push(Counted {
                place,
                variant: line.variant,
                quantity: line.quantity,
                value: total.subtract(discount).map_err(wrong)?,
            });
        }
        self.goods = found.total;
        self.discount = found.discount;
        let by_coupon = found.codes.iter();
        let by_coupon = by_coupon.filter_map(|code| Some((code.coupon?, &code.code)));
        let by_coupon: HashMap<_, _> = by_coupon.collect();
        let discounts = found.discounts.into_iter().map(|own| AppliedDiscount {
            name: own.name,
            code: own
                .coupon
                .and_then(|id| by_coupon.get(&id).copied().cloned()),
            coupon: own.coupon,
            amount: own.amount,
        });
        self.discounts = discounts.collect();
        let codes = found.codes.into_iter().map(|own| Code {
            code: own.code,
            reason: own.reason,
        });
        self.codes = codes.collect();
        Ok((counted, found.record))
    }

    /// Fills in the methods and the price of shipping. Says whether the tax can be calculated, and gives the facts of the chosen method.
    async fn ship(
        &mut self,
        database: &Database,
        market: i64,
        counted: &[Counted],
        to: &Destination,
    ) -> Result<(bool, Option<ShippingRecord>), CommandError> {
        let goods = counted.iter().map(|line| Goods {
            variant: line.variant,
            quantity: line.quantity,
            value: line.value,
        });
        let goods: Vec<_> = goods.collect();
        let address = ShippingAddress {
            country: to.country.clone(),
            postcode: to.postcode.clone(),
        };
        let offer = shipping_rates(database, market, &goods, &address).await?;
        self.shipping_needed = Some(offer.needed);
        if !offer.needed {
            return Ok((true, None));
        }
        let chosen = self.shipping_method.as_ref();
        let chosen = offer.methods.iter().find(|rate| Some(&rate.code) == chosen);
        self.shipping = chosen.map(|rate| rate.price);
        if self.shipping.is_none() {
            self.missing.push(why_not(&offer));
        }
        let record = self.shipping_method.as_deref();
        let record = record.and_then(|code| offer.record(code));
        self.shipping_methods = offer.methods;
        Ok((self.shipping.is_some(), record))
    }

    /// Fills in the tax and the total, and gives the facts. `None` if the shop has no rates.
    async fn tax(
        &mut self,
        database: &Database,
        market: i64,
        counted: &[Counted],
        to: &Destination,
    ) -> Result<Option<TaxRecord>, CommandError> {
        let lines = counted.iter().map(|line| TaxLine {
            variant: line.variant,
            value: line.value,
        });
        let order = Order {
            market,
            address: TaxAddress {
                country: to.country.clone(),
                postcode: to.postcode.clone(),
            },
            lines: lines.collect(),
            shipping: self.shipping,
            at: None,
        };
        let found = match taxes(database, &order).await {
            Ok(found) => found,
            Err(CommandError::Invalid(problems)) if is_mistake_of_the_shop(&problems) => {
                let country = &to.country;
                tracing::error!(market, country, "nobody can order: the tax is not set up");
                self.missing.push(Missing::Tax);
                return Ok(None);
            }
            Err(other) => return Err(other),
        };
        let record = found.record.clone();
        self.fill_in(counted, found);
        Ok(Some(record))
    }

    fn fill_in(&mut self, counted: &[Counted], found: OrderTax) {
        for (line, tax) in counted.iter().zip(found.lines) {
            self.lines[line.place].tax = Some(tax.sums.tax);
        }
        self.tax = Some(found.sums.tax);
        self.total = Some(found.sums.gross);
        self.prices_include_tax = Some(found.prices_include_tax);
        self.taxes = found.rates;
    }
}

/// Why there is no price for shipping, in words for the buyer. The reasons of each method are for staff.
fn why_not(offer: &Offer) -> Missing {
    let needs_postcode = |reason: &str| reason == "postcode_missing";
    if !offer.methods.is_empty() {
        Missing::ShippingMethod
    } else if offer
        .others
        .iter()
        .any(|other| needs_postcode(other.reason))
    {
        Missing::Postcode
    } else {
        Missing::NoShipping
    }
}

fn is_mistake_of_the_shop(problems: &ecomminux_kernel::command::Problems) -> bool {
    let is_own = |code: &str| matches!(code, "no_tax_rates" | "no_tax_settings");
    problems.iter().any(|problem| is_own(problem.code))
}

fn wrong(error: MoneyError) -> CommandError {
    CommandError::internal(error.to_string())
}
