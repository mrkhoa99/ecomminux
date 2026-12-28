//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::calculate::{Part, STANDARD, Taxable, TaxableLine, Taxed};
pub use crate::commands::{
    ChangedClasses, NewTaxRate, SavedTax, SetProductTaxClass, SetTaxRates, SetTaxSettings,
};
pub use crate::record::TaxRecord;
pub use crate::taxes::{
    Address, Answering, CALCULATION, LineTax, Order, OrderTax, OwnTax, RateTax, Sums,
    TaxCalculation, TaxLine,
};

pub const VIEW: Permission = Permission::new(
    "tax.view",
    "See tax rates and classes, and try the tax of goods",
);

/// Is not part of `pricing.edit`, because a mistake here means wrong tax for every order.
pub const EDIT: Permission = Permission::new("tax.edit", "Change tax rates, settings and classes");

/// The kind in the change log for the rates of a country.
pub const COUNTRY: &str = "tax.country";

/// The kind in the change log for the settings of a market. The ID is the one of the market.
pub const MARKET: &str = "tax.market";

/// The kind in the change log for the class of a product. The ID is the one of the product.
pub const PRODUCT: &str = "tax.product";

/// The tax of an order: for each line, for shipping, for each rate and for all together.
///
/// Ask before the transaction of a command begins, because a module can replace the calculation and ask a company. After 5 seconds,
/// the error is [`Temporary`](ecomminux_kernel::command::CommandError::Temporary). Without rates for the country or settings for
/// the market, there is an error. Never treat it as no tax.
pub async fn taxes(database: &Database, order: &Order) -> Result<OrderTax, CommandError> {
    crate::taxes::find(database, order).await
}
