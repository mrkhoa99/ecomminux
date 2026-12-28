//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::calculation::OrderAgain;
pub use crate::cancel::{CancelOrder, CancelOwnOrder, CancelReason, CancelledOrder};
pub use crate::finish::{FinishOrder, PaidOrder, PayOrder};
pub use crate::place::{PaymentChoice, PlaceOrder, PlacedOrder, SaveOrder};
pub use crate::recover::{RecoverNow, RecoverOrder};
pub use crate::store::{Address, Order, OrderLine, OrderSummary, State};
pub use crate::unpaid::ToPay;

/// Is not needed for the own orders of a buyer.
pub const VIEW: Permission = Permission::new("sales.view", "See orders, with names and addresses");

pub const EDIT: Permission = Permission::new("sales.edit", "Try stuck orders again");

/// Is not part of [`EDIT`], because it gives money back.
pub const CANCEL: Permission = Permission::new(
    "sales.cancel",
    "Cancel orders. Their money goes back to the buyers",
);

/// The kind in the change log for an order. After `created`, `confirmed` and `cancelled` come at most once each. `cancelled` can come after
/// `confirmed`, and is always the last.
pub const ORDER: &str = "sales.order";

/// An order with everything, for a caller that may see it. This does not check a permission.
pub async fn order(database: &Database, id: i64) -> Result<Order, CommandError> {
    let found = crate::store::by_id(database.read(), id).await?;
    found.ok_or(CommandError::NotFound("order"))
}

/// Calculates an order again from its own facts, for a caller that may see it. This does not check a permission.
///
/// The error is [`NotFound`](CommandError::NotFound) for an order from before orders kept their facts.
pub async fn calculate_again(database: &Database, id: i64) -> Result<OrderAgain, CommandError> {
    crate::calculation::again(database, id).await
}
