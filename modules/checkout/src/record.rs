//! The facts behind a total. An order keeps them, so that it can be calculated again.

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rate};
use promotion::api::DiscountRecord;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use shipping::api::ShippingRecord;
use tax::api::{RateTax, TaxRecord};

/// If the calculation changes, there is a new version, and the code of this one stays for old orders.
const VERSION: u32 = 1;

/// The facts of a total. They can be saved as JSON.
///
/// They say how the shop works inside, so they are never for buyers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Calculation {
    version: u32,
    market: i64,
    currency: Currency,
    discounts: DiscountRecord,
    /// `None` if nothing is shipped.
    shipping: Option<ShippingRecord>,
    tax: TaxRecord,
}

/// The result of calculating again. It has the same meaning as in the [`Totals`](crate::api::Totals).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct TotalsAgain {
    pub lines: Vec<LineAgain>,
    pub discounts: Vec<DiscountAgain>,
    pub goods: Amount,
    pub discount: Amount,
    pub shipping: Option<Amount>,
    pub tax: Amount,
    pub total: Amount,
    pub prices_include_tax: bool,
    pub taxes: Vec<RateTax>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct LineAgain {
    pub total: Amount,
    pub discount: Amount,
    pub tax: Amount,
    /// The facts have it too, so the answer for staff does not repeat it.
    #[serde(skip)]
    pub rate: Rate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct DiscountAgain {
    pub name: String,
    pub amount: Amount,
}

fn wrong(error: MoneyError) -> CommandError {
    CommandError::internal(error.to_string())
}

impl Calculation {
    pub(crate) fn new(
        market: i64,
        currency: Currency,
        discounts: DiscountRecord,
        shipping: Option<ShippingRecord>,
        tax: TaxRecord,
    ) -> Self {
        Self {
            version: VERSION,
            market,
            currency,
            discounts,
            shipping,
            tax,
        }
    }

    /// Calculates everything again, with nothing but these facts: no settings, no time and no company.
    pub fn again(&self) -> Result<TotalsAgain, CommandError> {
        if self.version != VERSION {
            let version = self.version;
            let text = format!("a calculation record has the unknown version {version}");
            return Err(CommandError::internal(text));
        }
        let discounts = self.discounts.again().map_err(wrong)?;
        let values = discounts.lines.iter();
        let values = values.map(|(total, discount)| total.subtract(*discount));
        let values = values.collect::<Result<Vec<_>, _>>().map_err(wrong)?;
        let shipping = self.shipping.as_ref();
        let shipping = shipping.map(|kept| kept.again(self.market, self.currency, &values));
        let shipping = shipping.transpose()?;
        let tax = self
            .tax
            .again(self.market, self.currency, &values, shipping)?;
        let lines = discounts.lines.iter().zip(&tax.lines);
        let lines = lines.map(|((total, discount), tax)| LineAgain {
            total: *total,
            discount: *discount,
            tax: tax.sums.tax,
            rate: tax.rate,
        });
        let names = discounts.discounts.into_iter();
        let names = names.map(|(name, amount)| DiscountAgain { name, amount });
        Ok(TotalsAgain {
            lines: lines.collect(),
            discounts: names.collect(),
            goods: discounts.total,
            discount: discounts.discount,
            shipping,
            tax: tax.sums.tax,
            total: tax.sums.gross,
            prices_include_tax: tax.prices_include_tax,
            taxes: tax.rates,
        })
    }
}
