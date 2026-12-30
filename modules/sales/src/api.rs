//! What other modules can use.

use ecomminux_kernel::access::{Caller, Permission};
use ecomminux_kernel::command::{CommandError, Database, Tx};
use ecomminux_kernel::money::Rate;
use sqlx::postgres::PgConnection;

pub use crate::calculation::OrderAgain;
pub use crate::cancel::{
    BEFORE_CANCEL, CancelOrder, CancelOwnOrder, CancelReason, CancelledOrder, Cancelling,
};
pub use crate::clean::{CleanOldOrders, CleanedOrders, FindNeeded, FindingOrders, keep_address_of};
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

/// A permission of its own, because nobody can undo it.
pub const CLEAN: Permission = Permission::new(
    "sales.clean",
    "Remove names and addresses from old orders of deleted customers. Nobody can undo it",
);

/// The kind in the change log for an order whose personal data was removed. The ID is that of the order, and the action is `cleaned`.
pub const DELETED_CUSTOMER_ORDER: &str = "sales.deleted_customer_order";

/// The kind in the change log for an order. After `created`, `confirmed` and `cancelled` come at most once each. `cancelled` can come after
/// `confirmed`, and is always the last.
pub const ORDER: &str = "sales.order";

/// An order with everything, for a caller that may see it. This does not check a permission.
pub async fn order(database: &Database, id: i64) -> Result<Order, CommandError> {
    order_now(&mut *database.read().acquire().await?, id).await
}

/// Some orders for a list, in the order of the IDs. Unknown ones are left out. This does not check a permission.
pub async fn orders(database: &Database, ids: &[i64]) -> Result<Vec<OrderSummary>, CommandError> {
    crate::store::by_ids(database.read(), ids).await
}

/// The same as [`order`] inside the transaction of a command, with what it has seen and changed.
pub async fn order_now(db: &mut PgConnection, id: i64) -> Result<Order, CommandError> {
    let found = crate::store::by_id(db, id).await?;
    found.ok_or(CommandError::NotFound("order"))
}

/// The tax rate of each line, in their order. `None` for an order from before orders kept their facts.
pub async fn line_rates(
    db: &mut PgConnection,
    order: i64,
) -> Result<Option<Vec<Rate>>, CommandError> {
    let Some(record) = crate::store::calculation(db, order).await? else {
        return Ok(None);
    };
    let lines = record.again()?.lines;
    Ok(Some(lines.iter().map(|line| line.rate).collect()))
}

/// The IDs of the orders of these payments, in any state.
pub async fn orders_of_payments(
    db: &mut PgConnection,
    payments: &[i64],
) -> Result<Vec<i64>, CommandError> {
    crate::store::all_orders_of(db, payments).await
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

/// All orders of a customer, the oldest first, for exporting their data. This does not check a permission.
pub async fn orders_of_customer(
    database: &Database,
    customer: i64,
) -> Result<Vec<Order>, CommandError> {
    crate::store::of_customer(database.read(), customer).await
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
