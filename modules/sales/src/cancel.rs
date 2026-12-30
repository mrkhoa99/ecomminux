//! Staff and buyers cancel orders. The goods and codes are free at once, and the money goes back.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use ecomminux_kernel::hook::CheckPlace;
use inventory::api::ReleaseStock;
use payment::api::MoneyBack;
use promotion::api::GiveBackCoupons;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{CANCEL, ORDER};
use crate::number;
use crate::store::{self, Locked, State};

/// Buyers see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CancelReason {
    CancelledByBuyer,
    /// The shop does not have the goods.
    NotAvailable,
    /// Nobody has accepted the parcel.
    NotAccepted,
    Other,
}

impl CancelReason {
    /// As it is saved.
    const fn word(self) -> &'static str {
        match self {
            Self::CancelledByBuyer => "cancelled_by_buyer",
            Self::NotAvailable => "not_available",
            Self::NotAccepted => "not_accepted",
            Self::Other => "other",
        }
    }
}

/// An order that staff or its buyer want to cancel.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Cancelling {
    pub order: i64,
}

/// Another module can refuse here, for example because a parcel has left. The order is locked.
pub const BEFORE_CANCEL: CheckPlace<Cancelling> = CheckPlace::new(
    "sales.before_cancel",
    "Before staff or a buyer cancel an order",
);

/// Cancels an order that is pending or confirmed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CancelOrder {
    pub order: i64,
    pub reason: CancelReason,
}

/// Cancels an own order that is still pending. A confirmed one may be on its way.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CancelOwnOrder {
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CancelledOrder {
    pub id: i64,
    pub number: String,
    pub state: State,
    /// What happens with the money.
    pub money: MoneyBack,
}

/// Gives back the goods and codes of an order, which must be locked.
pub(crate) async fn let_go(tx: &mut Tx, order: i64) -> Result<(), CommandError> {
    tx.run(&ReleaseStock { order }).await?;
    tx.run(&GiveBackCoupons { order }).await?;
    Ok(())
}

async fn lock(tx: &mut Tx, order: i64) -> Result<Locked, CommandError> {
    let found = store::lock(tx.db(), order).await?;
    let old = found.ok_or(CommandError::NotFound("order"))?;
    if old.state == State::Cancelled {
        return Err(CommandError::Conflict("this order is cancelled already"));
    }
    Ok(old)
}

async fn cancel(
    tx: &mut Tx,
    order: i64,
    old: Locked,
    reason: CancelReason,
) -> Result<CancelledOrder, CommandError> {
    BEFORE_CANCEL.run(tx, &Cancelling { order }).await?;
    let_go(tx, order).await?;
    let money = match old.payment {
        Some(payment) => payment::api::cancel(tx, payment).await?,
        None => MoneyBack::Nothing,
    };
    let state = State::Cancelled;
    store::finish(tx.db(), order, state, Some(reason.word())).await?;
    tx.record(ORDER, order, state.word());
    Ok(CancelledOrder {
        id: order,
        number: number::show(&old.number),
        state,
        money,
    })
}

impl Command for CancelOrder {
    const NAME: &'static str = "sales.cancel";
    const ACCESS: Access = Access::Needs(&CANCEL);
    type Output = CancelledOrder;

    async fn run(&self, tx: &mut Tx) -> Result<CancelledOrder, CommandError> {
        let old = lock(tx, self.order).await?;
        cancel(tx, self.order, old, self.reason).await
    }
}

impl Command for CancelOwnOrder {
    const NAME: &'static str = "sales.cancel_own";
    const ACCESS: Access = Access::Public;
    type Output = CancelledOrder;

    async fn run(&self, tx: &mut Tx) -> Result<CancelledOrder, CommandError> {
        let number = number::read(&self.number);
        let owner = tx.caller().to_string();
        let found = store::payment_of(tx.db(), &number, &owner).await?;
        let (order, _) = found.ok_or(CommandError::NotFound("order"))?;
        let old = lock(tx, order).await?;
        if old.state != State::Pending {
            let problem = "this order is confirmed already, so ask the shop to cancel it";
            return Err(CommandError::Conflict(problem));
        }
        cancel(tx, order, old, CancelReason::CancelledByBuyer).await
    }
}
