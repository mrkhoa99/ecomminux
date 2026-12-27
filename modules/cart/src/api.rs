//! What other modules can use.

use ecomminux_kernel::hook::CheckPlace;

pub use crate::commands::{AddLine, ChangedCart, EmptyCart, LineChange, RemoveLine, SetLine};
pub use crate::look::{CartNow, LineNow, LineProblem, look};
pub use crate::store::{CartLine, LockedCart, lock_cart};

/// The kind in the change log for a cart.
pub const CART: &str = "cart.cart";

/// Other modules can refuse a new or a larger line here. A smaller one and removing are always allowed, so that a buyer can get out of
/// a cart that breaks a new rule.
pub const BEFORE_CHANGE_LINE: CheckPlace<LineChange> = CheckPlace::new(
    "cart.before_change_line",
    "Before a line of a cart is added or gets more pieces",
);
