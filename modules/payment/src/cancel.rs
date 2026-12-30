//! Payments that the shop does not want any more, because what they are for is cancelled. All money
//! goes back, also if it comes later.

use std::time::Duration;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{Command, CommandError, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{PAYMENT, REFUND};
use crate::later::Later;
use crate::moves::{Money, MoveKind, MoveState, SavedMove, Sums, add, can_refund, lock};
use crate::provider::Reason;
use crate::queries::NoInput;
use crate::settle::settle;
use crate::store::{self, NewMove, Payment, State};

/// The last request for a payment may still be on its way to the provider for this time.
pub(crate) const ON_ITS_WAY: Duration = Duration::from_secs(60 * 60);

/// What happens with the money of a cancelled payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MoneyBack {
    /// The shop has none, or everything is back already.
    Nothing,
    /// The shop gives it back by itself.
    GoesBack,
    /// Staff must give it back.
    ByHand,
    /// The provider has not answered yet. If there is money, it goes back.
    NotKnown,
}

pub(crate) async fn cancel(tx: &mut Tx, id: i64) -> Result<MoneyBack, CommandError> {
    // Everybody else who changes the payment or adds a move needs this lock too.
    let found = store::lock(tx.db(), id).await?;
    let old = found.ok_or(CommandError::NotFound("payment"))?.payment;
    if old.cancelled_at.is_some() {
        return go_on(tx, id, false).await;
    }
    store::cancel(tx.db(), id).await?;
    tx.record(PAYMENT, id, "cancelled");
    let is_certain = match old.state {
        // Nobody was asked for money.
        State::New | State::ToCollect => true,
        State::Waiting => old.later == Some(Later::Transfer),
        _ => false,
    };
    if is_certain {
        let new = Payment {
            state: State::Declined,
            reason: Some(Reason::Cancelled),
            ..old
        };
        store::save_state(tx.db(), &new).await?;
        tx.record(PAYMENT, id, "declined");
    } else if !old.state.is_final() {
        tx.add_job(&AskCancelled { payment: id }).await?;
    }
    go_on(tx, id, true).await
}

/// Looks at a payment after each step. If it is cancelled, this remembers whether money must still go back.
///
/// With `may_start`, it gives back what is there. A refused refund must not start another one, because it would be refused for ever.
pub(crate) async fn go_on(
    tx: &mut Tx,
    id: i64,
    may_start: bool,
) -> Result<MoneyBack, CommandError> {
    let (known, moves) = lock(tx, id).await?;
    let payment = &known.payment;
    if payment.cancelled_at.is_none() {
        return Ok(MoneyBack::Nothing);
    }
    let sums = Sums::new(&known, &moves);
    let start = if !may_start {
        None
    } else if sums.held > 0 {
        Some((MoveKind::Release, sums.held))
    } else if sums.refundable() > 0 && can_refund(tx, payment)? {
        Some((MoveKind::Refund, sums.refundable()))
    } else {
        None
    };
    let money = if !payment.state.is_final() {
        MoneyBack::NotKnown
    } else if let Some((kind, minor)) = start {
        let amount = Amount::from_minor(minor, payment.amount.currency());
        add(tx, &new_move(id, kind, amount)).await?;
        MoneyBack::GoesBack
    } else if sums.held > 0 || sums.refundable() > 0 {
        MoneyBack::ByHand
    } else if moves.iter().any(|one| !one.state.is_final()) {
        MoneyBack::GoesBack
    } else {
        MoneyBack::Nothing
    };
    store::set_owes(tx.db(), id, money != MoneyBack::Nothing).await?;
    Ok(money)
}

const fn new_move(payment: i64, kind: MoveKind, amount: Amount) -> NewMove<'static> {
    NewMove {
        payment,
        kind,
        amount,
        state: MoveState::New,
        reference: None,
        note: None,
    }
}

/// Lets the held money of a cancelled payment go again, after the provider has refused it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReleasePayment {
    pub payment: i64,
}

impl Command for ReleasePayment {
    const NAME: &'static str = "payment.release";
    const ACCESS: Access = Access::Needs(&REFUND);
    type Output = SavedMove;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMove, CommandError> {
        let (known, moves) = lock(tx, self.payment).await?;
        let held = Sums::new(&known, &moves).held;
        if known.payment.cancelled_at.is_none() {
            let problem = "only the money of a cancelled payment can be let go";
            return Err(CommandError::Conflict(problem));
        }
        if held == 0 {
            let problem = "no money of this payment is held";
            return Err(CommandError::Conflict(problem));
        }
        let amount = Amount::from_minor(held, known.payment.amount.currency());
        add(tx, &new_move(self.payment, MoveKind::Release, amount)).await
    }
}

/// A cancelled payment whose money is not back yet.
#[derive(Serialize, JsonSchema)]
pub(crate) struct OwedPayment {
    #[serde(flatten)]
    payment: Payment,
    money: Money,
}

/// The oldest first.
pub(crate) async fn list_owed(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<OwedPayment>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let db = read.database.read();
    let owed = store::owed(db, after, limit).await?;
    let ids: Vec<_> = owed.iter().map(|known| known.payment.id).collect();
    let mut moves = store::moves_of(db, &ids).await?;
    let found = owed.into_iter().map(|known| {
        let own = moves.remove(&known.payment.id).unwrap_or_default();
        let money = Money::new(&known, own);
        let payment = known.payment;
        OwedPayment { payment, money }
    });
    Ok(Page::new(found.collect(), &page, |one| one.payment.id))
}

/// Asks what became of a payment that was cancelled before it had a result. Nobody else looks at it for so long.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct AskCancelled {
    payment: i64,
}

impl Job for AskCancelled {
    const NAME: &'static str = "payment.ask_cancelled";

    /// About 40 days, because the pauses grow to an hour.
    const ATTEMPTS: u32 = 1000;

    /// Most of them only wait for a provider.
    const AT_ONCE: u32 = 16;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let payment = settle(work.database(), self.payment).await?;
        if payment.state.is_final() {
            return Ok(());
        }
        if work.is_last_attempt() {
            tracing::error!(
                payment = self.payment,
                "a cancelled payment has no result, and the shop stops looking"
            );
        }
        Err(CommandError::Temporary(Temporary::Outside))
    }
}
