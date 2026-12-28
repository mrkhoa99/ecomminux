//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::finish::{FinishOrder, PaidOrder, PayOrder};
pub use crate::place::{PaymentChoice, PlaceOrder, PlacedOrder, SaveOrder};
pub use crate::recover::{RecoverNow, RecoverOrder};
pub use crate::store::{Address, Order, OrderLine, OrderSummary, State};

/// Is not needed for the own orders of a buyer.
pub const VIEW: Permission = Permission::new("sales.view", "See orders, with names and addresses");

pub const EDIT: Permission = Permission::new("sales.edit", "Try stuck orders again");

/// The kind in the change log for an order. After `created`, either `confirmed` or `cancelled` comes exactly once.
pub const ORDER: &str = "sales.order";

/// An order with everything, for a caller that may see it. This does not check a permission.
pub async fn order(database: &Database, id: i64) -> Result<Order, CommandError> {
    let found = crate::store::by_id(database.read(), id).await?;
    found.ok_or(CommandError::NotFound("order"))
}
