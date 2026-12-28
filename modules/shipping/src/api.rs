//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::check::{WeightPrice, is_code as is_method_code, is_postcode};
pub use crate::commands::{
    AddMethod, EditMethod, NewWeight, SavedMethod, SavedWeights, SetWeights,
};
pub use crate::rates::{
    Address, Answering, Goods, NotOffered, Offer, OwnRates, Parcel, ParcelGoods, RATES, Rate,
    Rates, ShippingRates,
};
pub use crate::record::ShippingRecord;

pub const VIEW: Permission = Permission::new(
    "shipping.view",
    "See shipping methods and weights, and try addresses",
);

/// Is not part of `pricing.edit`, so that a caller who sets prices cannot send everything for free.
pub const EDIT: Permission = Permission::new(
    "shipping.edit",
    "Add and change shipping methods and weights",
);

/// The kind in the change log for a method.
pub const METHOD: &str = "shipping.method";

/// The kind in the change log for a weight. The ID is the one of the variant.
pub const WEIGHT: &str = "shipping.weight";

/// The shipping methods for goods and an address in a market, and what they cost.
///
/// Ask before the transaction of a command begins, because a module can replace the calculation and ask a company. After 5 seconds,
/// the error is [`Temporary`](ecomminux_kernel::command::CommandError::Temporary).
pub async fn shipping_rates(
    database: &Database,
    market: i64,
    goods: &[Goods],
    address: &Address,
) -> Result<Offer, CommandError> {
    crate::rates::find(database, market, goods, address).await
}
