//! What other modules can use.

use std::time::SystemTime;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::UnitPrice;
use sqlx::postgres::PgExecutor;

pub use crate::calculate::{Calculated, CurrentPrice, PriceContext, Reason, UNIT_PRICE};
pub use crate::commands::{NewBasePrice, SavedBasePrice, SavedBasePrices, SetBasePrices};
pub use crate::lists::{
    AddPriceList, EditPriceList, NewListPrice, SavedListPrice, SavedListPrices, SavedPriceList,
    SetListPrices,
};
pub use crate::load::LoadBasePrices;
pub use crate::periods::{PriceOffers, PricePeriod, price_changes, price_offers};
use crate::store;

pub const VIEW: Permission =
    Permission::new("pricing.view", "See prices and price lists, also of drafts");

/// Is not part of `catalog.edit`, so that a caller who writes descriptions cannot change what they cost.
pub const EDIT: Permission = Permission::new("pricing.edit", "Set and remove prices");

/// The kind in the change log for a variant with another price. The ID is the one of the variant.
pub const VARIANT: &str = "pricing.variant";

/// The kind in the change log for a price list.
pub const PRICE_LIST: &str = "pricing.price_list";

/// The price of each line, which is a variant and a quantity, in the same order. `at` is now or later, and `None` means now.
///
/// It is the lowest price that counts, changed by the rules at [`UNIT_PRICE`]. If one line has no answer, because a rule fails or
/// its total is too large, there is an error for all.
///
/// `None` in the answer means that there is no price, so the variant cannot be sold. Never treat it as free.
pub async fn current_prices(
    database: &Database,
    market: i64,
    asked: &[(i64, u32)],
    at: Option<SystemTime>,
) -> Result<Vec<Option<CurrentPrice>>, CommandError> {
    crate::current::find(database, market, asked, at).await
}

/// The base price of one unit in this market for each of the variants, in the same order.
///
/// `None` means that nobody has set a price, so the variant cannot be sold there. Never treat it as free.
pub async fn base_prices(
    db: impl PgExecutor<'_>,
    market: i64,
    variants: &[i64],
) -> Result<Vec<Option<UnitPrice>>, CommandError> {
    store::of_variants(db, market, variants).await
}
