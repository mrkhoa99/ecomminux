//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::{CommandError, Database, Tx};
use sqlx::postgres::PgConnection;

pub use crate::cancel::{MoneyBack, ReleasePayment};
pub use crate::later::{Later, ReceivePayment, Received};
pub use crate::methods::{NewMethod, SavedMethods, SetMethods};
pub use crate::moves::{CapturePayment, Move, MoveKind, MoveState, NewRefund, SavedMove};
pub use crate::notice::{About, Notice};
pub use crate::provider::{
    Answer, Answering, Ask, MoveAnswer, MoveAsk, Provider, Providers, Reason, Token, add_provider,
    providers,
};
pub use crate::settle::{NewPayment, Trial, TryPayment};
pub use crate::store::{Payment, State};

pub const VIEW: Permission = Permission::new("payment.view", "See payments and payment methods");

pub const EDIT: Permission = Permission::new(
    "payment.edit",
    "Change the payment methods of markets, and try test payments",
);

pub const RECEIVE: Permission = Permission::new(
    "payment.receive",
    "Mark the money of COD and bank transfers as received",
);

pub const CAPTURE: Permission =
    Permission::new("payment.capture", "Take money that a provider holds");

pub const REFUND: Permission = Permission::new("payment.refund", "Give money back to buyers");

/// The kind in the change log for a capture. After `created`, one of `done` and `refused` comes at most once.
pub const CAPTURED: &str = "payment.capture";

/// The kind in the change log for a refund. After `created`, one of `done` and `refused` comes at most once.
pub const REFUNDED: &str = "payment.refund";

/// The kind in the change log for held money that is let go. After `created`, one of `done` and `refused` comes at most once.
pub const RELEASED: &str = "payment.release";

/// The kind in the change log for a payment. One of `approved`, `declined` and `received` comes at most once, and is the result. `cancelled` comes at
/// most once, before or after it.
pub const PAYMENT: &str = "payment.payment";

/// The kind in the change log for the methods of a market. The ID is the one of the market.
pub const MARKET: &str = "payment.market";

/// Saves a payment together with the change that needs it, such as a new order. Nothing is paid yet: call [`settle`] after the
/// command is saved. If nobody does, a job does it after one minute.
///
/// A payment that comes later has its first state at once, see [`Later`]. If [`lets_ship`](State::lets_ship) is true for it, nobody has
/// to wait.
///
/// The error is a [`Conflict`](CommandError::Conflict) if there is a payment for the same purpose already that was not
/// declined.
pub async fn start(tx: &mut Tx, new: &NewPayment) -> Result<Payment, CommandError> {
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

/// These payments, in any order. Unknown ones are left out. This does not check a permission.
pub async fn payments(database: &Database, ids: &[i64]) -> Result<Vec<Payment>, CommandError> {
    crate::store::by_ids(database.read(), ids).await
}

/// The payments for this kind of record that come later and are not received yet, above the ID `after`, the oldest first.
pub async fn unpaid(
    database: &Database,
    kind: &str,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Payment>, CommandError> {
    crate::store::unpaid(database.read(), kind, after, limit).await
}

/// Gives money back, together with the change that needs it. A job asks the provider after the command is saved. Follow [`REFUNDED`] for the result.
///
/// The error is a [`Conflict`](CommandError::Conflict) if nothing was taken or the provider cannot refund, and a mistake at `amount` if it is more
/// than what is left.
pub async fn refund(tx: &mut Tx, new: &NewRefund) -> Result<SavedMove, CommandError> {
    crate::moves::refund(tx, new).await
}

/// The shop does not want the money of this payment any more, because what it is for is cancelled. Everything that was taken goes back, and what is held is
/// let go. This is also true for money that comes later. It is saved with the command, and a second time changes nothing.
///
/// This does not check a permission. The payments whose money is not back yet are in `/v1/admin/payment/owed-payments`.
pub async fn cancel(tx: &mut Tx, id: i64) -> Result<MoneyBack, CommandError> {
    crate::cancel::cancel(tx, id).await
}

/// Takes all money that a provider holds for this payment, and waits up to about 20 seconds for the result. Without held money, it does nothing. Never
/// call it inside a transaction. It never takes money twice.
///
/// It says nothing about the result, because this can change until the next transaction: ask [`has_money`] there. The caller checks who may do it.
pub async fn take(database: &Database, id: i64) -> Result<(), CommandError> {
    crate::take::take(database, id).await
}

/// May the goods leave? Yes if the shop has taken or received money, or the buyer pays at the door. Nobody else can change the payment until the end of
/// the command.
pub async fn has_money(tx: &mut Tx, id: i64) -> Result<bool, CommandError> {
    crate::take::has_money(tx, id).await
}

/// What became of a move of money, as it is saved.
pub async fn move_state(database: &Database, id: i64) -> Result<MoveState, CommandError> {
    let found = crate::store::move_state(database.read(), id).await?;
    found.ok_or(CommandError::NotFound("move of money"))
}

/// The refunds of a payment that are done, the oldest first.
pub async fn refunds(db: &mut PgConnection, payment: i64) -> Result<Vec<Move>, CommandError> {
    let mut moves = crate::store::moves(db, payment).await?;
    moves.retain(|one| one.kind == MoveKind::Refund && one.state == MoveState::Done);
    moves.reverse();
    Ok(moves)
}

/// The payments that these captures, refunds and releases belong to. Their IDs are in the change log.
pub async fn payments_of_moves(
    db: &mut PgConnection,
    moves: &[i64],
) -> Result<Vec<i64>, CommandError> {
    crate::store::payments_of_moves(db, moves).await
}
