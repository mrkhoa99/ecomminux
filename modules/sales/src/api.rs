//! What other modules can use.

use ecomminux_kernel::access::{Caller, Permission};
use ecomminux_kernel::command::{CommandError, Database, Tx};

pub use crate::calculation::OrderAgain;
pub use crate::cancel::{
    BEFORE_CANCEL, CancelOrder, CancelOwnOrder, CancelReason, CancelledOrder, Cancelling,
};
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

/// The state and the payment of a locked order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LockedOrder {
    pub state: State,
    /// `None` if it costs nothing.
    pub payment: Option<i64>,
}

/// Nobody else can change this order until the end of the command. Lock it before stock and payments.
pub async fn lock_order(tx: &mut Tx, id: i64) -> Result<LockedOrder, CommandError> {
    let found = crate::store::lock(tx.db(), id).await?;
    let found = found.ok_or(CommandError::NotFound("order"))?;
    let (state, payment) = (found.state, found.payment);
    Ok(LockedOrder { state, payment })
}

/// An order of this caller, by its number for people. For an order of somebody else, the error is the same as for one that does not exist.
pub async fn own_order(
    database: &Database,
    caller: &Caller,
    number: &str,
) -> Result<Order, CommandError> {
    let number = crate::number::read(number);
    let found = crate::store::by_number(database.read(), &number, &caller.to_string()).await?;
    found.ok_or(CommandError::NotFound("order"))
}

/// The IDs of confirmed orders above `after`, the oldest first. For building an index, because it can read many others.
pub async fn confirmed_orders(
    database: &Database,
    after: i64,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    crate::store::confirmed(database.read(), after, limit).await
}

/// Calculates an order again from its own facts, for a caller that may see it. This does not check a permission.
///
/// The error is [`NotFound`](CommandError::NotFound) for an order from before orders kept their facts.
pub async fn calculate_again(database: &Database, id: i64) -> Result<OrderAgain, CommandError> {
    crate::calculation::again(database, id).await
}
