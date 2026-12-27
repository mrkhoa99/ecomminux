//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::UnitPrice;
use sqlx::postgres::PgExecutor;

pub use crate::commands::{NewBasePrice, SavedBasePrice, SavedBasePrices, SetBasePrices};
pub use crate::load::LoadBasePrices;
use crate::store;

pub const VIEW: Permission = Permission::new("pricing.view", "See base prices, also of drafts");

/// Is not part of `catalog.edit`, so that a caller who writes descriptions cannot change what they cost.
pub const EDIT: Permission = Permission::new("pricing.edit", "Set and remove prices");

/// The kind in the change log for a variant with another price. The ID is the one of the variant.
pub const VARIANT: &str = "pricing.variant";

/// The price of one unit in this market for each of the variants, in the same order.
///
/// `None` means that nobody has set a price, so the variant cannot be sold there. Never treat it as free.
pub async fn base_prices(
    db: impl PgExecutor<'_>,
    market: i64,
    variants: &[i64],
) -> Result<Vec<Option<UnitPrice>>, CommandError> {
    store::of_variants(db, market, variants).await
}
