//! The facts behind the price of shipping. An order keeps them, so that it can be calculated again.

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, Currency};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Terms;
use crate::rates::{Address, Parcel, ParcelGoods, Rate, price, weigh};

/// Orders keep this for ever, so it must always be possible to read an old one. See the samples in the tests of the checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShippingRecord {
    method: String,
    #[schemars(extend("x-personal" = false))]
    name: String,
    country: String,
    #[schemars(extend("x-personal" = true))]
    postcode: Option<String>,
    /// Only what is shipped.
    goods: Vec<KeptGoods>,
    price: Kept,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct KeptGoods {
    /// The place in the question, from 0.
    line: usize,
    variant: i64,
    quantity: u32,
    grams: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "KeptShipping")]
enum Kept {
    /// A method of the shop, as it was then.
    Terms(Terms),
    /// What another module has answered. It cannot be calculated here.
    Answer(Amount),
}

impl ShippingRecord {
    pub(crate) fn new(parcel: &Parcel, rate: &Rate) -> Self {
        let goods = parcel.goods.iter().map(|one| KeptGoods {
            line: one.line,
            variant: one.variant,
            quantity: one.quantity,
            grams: one.grams,
        });
        Self {
            method: rate.code.clone(),
            name: rate.name.clone(),
            country: parcel.address.country.clone(),
            postcode: parcel.address.postcode.clone(),
            goods: goods.collect(),
            price: match &rate.terms {
                Some(terms) => Kept::Terms(terms.clone()),
                None => Kept::Answer(rate.price),
            },
        }
    }

    /// The price, with nothing but these facts. `values` is what each line of the question costs after discounts.
    pub fn again(
        &self,
        market: i64,
        currency: Currency,
        values: &[Amount],
    ) -> Result<Amount, CommandError> {
        let terms = match &self.price {
            Kept::Answer(price) => return Ok(*price),
            Kept::Terms(terms) => terms,
        };
        let wrong = |what: &str| CommandError::internal(format!("a kept shipping method: {what}"));
        let mut goods = Vec::with_capacity(self.goods.len());
        for one in &self.goods {
            goods.push(ParcelGoods {
                line: one.line,
                variant: one.variant,
                quantity: one.quantity,
                grams: one.grams,
                value: *values.get(one.line).ok_or_else(|| wrong("no line"))?,
            });
        }
        let address = Address {
            country: self.country.clone(),
            postcode: self.postcode.clone(),
        };
        let parcel = weigh(market, currency, address, goods)?;
        price(terms, &parcel).map_err(wrong)
    }
}
