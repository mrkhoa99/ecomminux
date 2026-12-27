//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database, Tx};

pub use crate::methods::{NewMethod, SavedMethods, SetMethods};
pub use crate::provider::{
    Answer, Answering, Ask, Provider, Providers, Reason, Token, add_provider, providers,
};
pub use crate::settle::{NewPayment, Trial, TryPayment};
pub use crate::store::{Payment, State};

pub const VIEW: Permission = Permission::new("payment.view", "See payments and payment methods");

pub const EDIT: Permission = Permission::new(
    "payment.edit",
    "Change the payment methods of markets, and try test payments",
);

/// The kind in the change log for a payment. `approved` or `declined` comes exactly once.
pub const PAYMENT: &str = "payment.payment";

/// The kind in the change log for the methods of a market. The ID is the one of the market.
pub const MARKET: &str = "payment.market";

/// Saves a payment together with the change that needs it, such as a new order. Nothing is paid yet: call [`settle`] after the
/// command is saved. If nobody does, a job does it after one minute.
///
/// The error is a [`Conflict`](CommandError::Conflict) if there is a payment for the same purpose already that was not
/// declined.
pub async fn start(tx: &mut Tx, new: &NewPayment) -> Result<i64, CommandError> {
    crate::settle::start(tx, new).await
}

/// Asks the provider, and saves the result. Never call it inside a transaction, because it can take 20 seconds. Call it as often as you like, because
/// it never pays twice.
///
/// Without an answer, the payment is still [`Sent`](State::Sent) afterwards. This is not an error, and never means that the
/// payment was declined.
pub async fn settle(database: &Database, id: i64) -> Result<Payment, CommandError> {
    crate::settle::settle(database, id).await
}

/// The payment as it is saved. It does not ask the provider.
pub async fn payment(database: &Database, id: i64) -> Result<Payment, CommandError> {
    let found = crate::store::payment(database.read(), id).await?;
    found.ok_or(CommandError::NotFound("payment"))
}
