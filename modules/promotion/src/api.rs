//! What other modules can use.

use std::time::SystemTime;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::calculate::NotUsed;
pub use crate::cart::{
    CodeNotUsed, CodeResult, Discount, DiscountPart, DiscountedLine, Discounts, OtherPromotion,
};
pub use crate::commands::{AddPromotion, EditPromotion, SavedPromotion};
pub use crate::coupons::{
    AddCoupons, EditCoupon, GiveBackCoupons, NewCoupon, SavedCoupon, SavedCoupons, UseCoupons,
    read_codes,
};
pub use crate::record::{DiscountRecord, DiscountsAgain};

pub const VIEW: Permission = Permission::new(
    "promotion.view",
    "See promotions, also drafts, and try carts",
);

/// Is not part of `pricing.edit`, so that a caller who sets prices cannot give discounts on everything.
pub const EDIT: Permission = Permission::new("promotion.edit", "Add and change promotions");

/// The kind in the change log for a promotion.
pub const PROMOTION: &str = "promotion.promotion";

/// The kind in the change log for a coupon.
pub const COUPON: &str = "promotion.coupon";

/// The discounts of a cart in a market. Each line is a variant and a quantity. `at` is now or later, and `None` means now.
///
/// `group` is the one of the buyer, see `pricing::api::buyer_group`.
///
/// `codes` has up to 10 coupon codes, as buyers enter them. The answer says for each whether it counts. This does not use them. Run
/// [`UseCoupons`] when the order is saved.
///
/// If the total does not fit, the error names the field `lines`.
pub async fn discounts(
    database: &Database,
    market: i64,
    group: Option<i64>,
    lines: &[(i64, u32)],
    codes: &[&str],
    at: Option<SystemTime>,
) -> Result<Discounts, CommandError> {
    crate::cart::find(database, (market, group), lines, codes, at).await
}
