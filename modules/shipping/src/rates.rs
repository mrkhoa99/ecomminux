//! Which methods an address gets, and what they cost.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::time::Duration;

use catalog::api::{delivery_kinds, markets, variants};
use ecomminux_kernel::command::{CommandError, Database, Problems, Temporary};
use ecomminux_kernel::money::{Amount, Currency};
use ecomminux_kernel::service::Service;
use schemars::JsonSchema;
use serde::Serialize;

use crate::check::{Terms, is_code, postcode};
use crate::record::ShippingRecord;
use crate::store;

/// How long a replacement may take. A buyer does not wait longer.
const WITHIN: Duration = Duration::from_secs(5);

const MOST_METHODS: usize = 50;

/// Where goods go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    /// Such as `FR`. It must be one of the market.
    pub country: String,
    /// As the buyer has entered it. Not every country has them.
    pub postcode: Option<String>,
}

/// A line of an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goods {
    pub variant: i64,
    pub quantity: u32,
    /// What the whole line costs, in the currency of the market.
    pub value: Amount,
}

/// What must be sent. Only goods that are shipped are in it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Parcel {
    pub market: i64,
    pub currency: Currency,
    /// The country is one of the market. The postcode is in large letters without spaces and hyphens.
    pub address: Address,
    pub goods: Vec<ParcelGoods>,
    grams: Option<u64>,
    value: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParcelGoods {
    /// The place in the question.
    pub(crate) line: usize,
    pub variant: i64,
    pub quantity: u32,
    /// Of one piece. `None` if nobody has set the weight. It is never zero.
    pub grams: Option<u32>,
    /// What the whole line costs.
    pub value: Amount,
}

impl Parcel {
    /// Of everything together. `None` if one weight is missing.
    pub fn grams(&self) -> Option<u64> {
        self.grams
    }

    /// What everything costs together.
    pub fn value(&self) -> Amount {
        self.value
    }
}

/// A method that a buyer can choose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Rate {
    /// Names the method in an order.
    pub code: String,
    /// For buyers.
    pub name: String,
    pub price: Amount,
    /// Only for the methods of the shop.
    #[serde(skip)]
    pub(crate) terms: Option<Terms>,
}

impl Rate {
    /// `code` is 1 to 40 lowercase letters, digits or underscores.
    pub fn new(code: impl Into<String>, name: impl Into<String>, price: Amount) -> Self {
        let (code, name) = (code.into(), name.into());
        Self {
            code,
            name,
            price,
            terms: None,
        }
    }
}

/// A method that does not fit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct NotOffered {
    pub code: String,
    pub name: String,
    /// A word for staff, such as `too_heavy`.
    pub reason: &'static str,
}

impl NotOffered {
    pub fn new(code: impl Into<String>, name: impl Into<String>, reason: &'static str) -> Self {
        let (code, name) = (code.into(), name.into());
        Self { code, name, reason }
    }
}

/// What a calculation gives back, in any order.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Rates {
    /// Each code once, and at most 50.
    pub methods: Vec<Rate>,
    /// For staff. It can be empty.
    pub others: Vec<NotOffered>,
}

/// The future of [`ShippingRates::rates`].
pub type Answering<'a> = Pin<Box<dyn Future<Output = Result<Rates, CommandError>> + Send + 'a>>;

/// Calculates what a parcel costs.
pub trait ShippingRates: Send + Sync {
    /// It never runs inside the transaction of a command, so it may ask a company. After 5 seconds, it is stopped, and the
    /// caller can try again. No price is below zero, and all are in the currency of the parcel.
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> Answering<'a>;
}

/// Another module can replace the calculation, for example to ask a shipping company.
pub const RATES: Service<dyn ShippingRates> = Service::new(
    "shipping.rates",
    "Finds the shipping methods for goods and an address, and their prices",
);

/// The calculation of this module, with the methods of the shop.
pub struct OwnRates;

impl ShippingRates for OwnRates {
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> Answering<'a> {
        Box::pin(async move {
            let mut rates = Rates::default();
            for method in store::active(database.read(), parcel.market).await? {
                let (code, name) = (method.code, method.terms.name.clone());
                match price(&method.terms, parcel) {
                    Ok(price) => rates.methods.push(Rate {
                        terms: Some(method.terms),
                        ..Rate::new(code, name, price)
                    }),
                    Err(reason) => rates.others.push(NotOffered::new(code, name, reason)),
                }
            }
            Ok(rates)
        })
    }
}

/// What a method costs, or why it does not fit.
pub(crate) fn price(method: &Terms, parcel: &Parcel) -> Result<Amount, &'static str> {
    if !method.countries.is_empty() && !method.countries.contains(&parcel.address.country) {
        return Err("country");
    }
    if !method.only_postcodes.is_empty() || !method.not_postcodes.is_empty() {
        let postcode = parcel.address.postcode.as_deref();
        let postcode = postcode.ok_or("postcode_missing")?;
        let is_in = |rules: &[String]| rules.iter().any(|rule| postcode.starts_with(rule));
        let is_wanted = method.only_postcodes.is_empty() || is_in(&method.only_postcodes);
        if !is_wanted || is_in(&method.not_postcodes) {
            return Err("postcode");
        }
    }
    let needs_weight = method.rates.iter().any(|rate| rate.up_to.is_some());
    let grams = match parcel.grams {
        None if needs_weight => return Err("weight_missing"),
        grams => grams.unwrap_or(0),
    };
    let fits = |up_to: Option<u32>| up_to.is_none_or(|up_to| grams <= u64::from(up_to));
    let rate = method.rates.iter().find(|rate| fits(rate.up_to));
    let rate = rate.ok_or("too_heavy")?;
    // Both are in the currency of the market.
    let is_free = |from: Amount| parcel.value.minor() >= from.minor();
    match method.free_from.is_some_and(is_free) {
        true => Ok(Amount::zero(rate.price.currency())),
        false => Ok(rate.price),
    }
}

/// The methods for goods and an address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Offer {
    /// `false` if nothing is shipped. Then there are no methods, and the buyer chooses none.
    pub needed: bool,
    /// `None` if a weight is missing. A higher one than 4,294,967,295 is this number.
    pub grams: Option<u32>,
    /// The cheapest first, and then by code.
    pub methods: Vec<Rate>,
    /// By code.
    pub others: Vec<NotOffered>,
    /// `None` if nothing is shipped.
    #[serde(skip)]
    parcel: Option<Parcel>,
}

impl Offer {
    /// The facts behind the price of one of the methods, for an order. Never for buyers.
    pub fn record(&self, method: &str) -> Option<ShippingRecord> {
        let rate = self.methods.iter().find(|rate| rate.code == method)?;
        Some(ShippingRecord::new(self.parcel.as_ref()?, rate))
    }
}

pub(crate) fn wrong(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

pub(crate) fn too_large() -> CommandError {
    wrong("lines", "too_large", "The value of the lines is too large")
}

pub(crate) async fn find(
    database: &Database,
    market: i64,
    goods: &[Goods],
    address: &Address,
) -> Result<Offer, CommandError> {
    let parcel = pack(database, market, goods, address).await?;
    if parcel.goods.is_empty() {
        return Ok(Offer {
            needed: false,
            grams: Some(0),
            methods: Vec::new(),
            others: Vec::new(),
            parcel: None,
        });
    }
    let service = RATES.get(database.services())?;
    let rates = tokio::time::timeout(WITHIN, service.rates(database, &parcel));
    let rates = rates.await.unwrap_or_else(|_| {
        tracing::warn!("the shipping rates took too long");
        Err(CommandError::Temporary(Temporary::TimeLimit))
    })?;
    if let Some(problem) = mistake(&rates, parcel.currency) {
        tracing::error!(problem, "the answer of the service shipping.rates is wrong");
        return Err(CommandError::internal("the shipping rates are wrong"));
    }
    let Rates {
        mut methods,
        mut others,
    } = rates;
    if RATES.replacement(database.services())?.is_some() {
        // It may use a method of the shop with another price.
        methods.iter_mut().for_each(|rate| rate.terms = None);
    }
    methods.sort_by(|a, b| (a.price.minor(), &a.code).cmp(&(b.price.minor(), &b.code)));
    others.sort_by(|a, b| a.code.cmp(&b.code));
    let grams = |grams| u32::try_from(grams).unwrap_or(u32::MAX);
    Ok(Offer {
        needed: true,
        grams: parcel.grams.map(grams),
        methods,
        others,
        parcel: Some(parcel),
    })
}

/// What is wrong with the answer of a replacement.
fn mistake(rates: &Rates, currency: Currency) -> Option<&'static str> {
    let mut codes = HashSet::new();
    let methods = &rates.methods;
    if methods.len() > MOST_METHODS {
        return Some("more than 50 methods");
    }
    methods.iter().find_map(|rate| {
        if !is_code(&rate.code) {
            Some("a wrong code")
        } else if !codes.insert(&rate.code) {
            Some("a code twice")
        } else if rate.price.currency() != currency {
            Some("a price in another currency")
        } else if rate.price.minor() < 0 {
            Some("a price below zero")
        } else {
            None
        }
    })
}

/// Checks the question, and finds what is shipped.
async fn pack(
    database: &Database,
    market: i64,
    goods: &[Goods],
    address: &Address,
) -> Result<Parcel, CommandError> {
    let db = database.read();
    let all = markets(db).await?;
    let known = all.iter().find(|known| known.id == market);
    let known = known.ok_or(CommandError::NotFound("market"))?;
    let currency = known.currency;
    if !known.countries.contains(&address.country) {
        let message = "This market does not sell to this country";
        return Err(wrong("country", "unknown", message));
    }
    let entered = address.postcode.as_deref().map(str::trim);
    let postcode = match entered.filter(|text| !text.is_empty()) {
        None => None,
        Some(text) => Some(postcode(text).ok_or_else(|| {
            let message = "Enter up to 12 letters and digits";
            wrong("postcode", "invalid", message)
        })?),
    };
    let ids: Vec<_> = goods.iter().map(|line| line.variant).collect();
    let kinds = delivery_kinds(database.hooks())?;
    let found = variants(db, &kinds, &ids).await?;
    let known: HashSet<_> = found.iter().map(|variant| variant.id).collect();
    if !ids.iter().all(|id| known.contains(id)) {
        let message = "One of these variants does not exist";
        return Err(wrong("lines", "unknown", message));
    }
    // If no module knows the delivery kind any more, it can be something heavy.
    let is_shipped =
        |kind: Option<catalog::api::DeliveryKind>| kind.is_none_or(|kind| kind.is_shipped());
    let shipped = found.iter().filter(|variant| is_shipped(variant.delivery));
    let shipped: Vec<_> = shipped.map(|variant| variant.id).collect();
    let weights: HashMap<_, _> = store::weights(db, &shipped).await?.into_iter().collect();
    let shipped: HashSet<_> = shipped.into_iter().collect();
    let goods = goods.iter().enumerate();
    let goods = goods.filter(|(_, line)| shipped.contains(&line.variant));
    let goods = goods.map(|(place, line)| ParcelGoods {
        line: place,
        variant: line.variant,
        quantity: line.quantity,
        grams: weights.get(&line.variant).copied(),
        value: line.value,
    });
    let goods: Vec<_> = goods.collect();
    if goods.iter().any(|line| line.value.currency() != currency) {
        let text = "a value is not in the currency of the market";
        return Err(CommandError::internal(text));
    }
    let country = address.country.clone();
    weigh(market, currency, Address { country, postcode }, goods)
}

/// Adds up the weight and the value.
pub(crate) fn weigh(
    market: i64,
    currency: Currency,
    address: Address,
    goods: Vec<ParcelGoods>,
) -> Result<Parcel, CommandError> {
    let value = Amount::sum(currency, goods.iter().map(|line| line.value));
    let value = value.map_err(|_| too_large())?;
    // Many lines with the highest weight and quantity do not fit. Too heavy is too heavy.
    let grams = goods.iter().try_fold(0_u64, |sum, line| {
        let line = u64::from(line.quantity) * u64::from(line.grams?);
        Some(sum.saturating_add(line))
    });
    Ok(Parcel {
        market,
        currency,
        address,
        goods,
        grams,
        value,
    })
}
