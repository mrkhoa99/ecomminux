//! The result of a payment finishes its order, once.

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, Follow};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use payment::api::{PAYMENT, Payment, Reason, State as Paid, payment, settle};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::ORDER;
use crate::cancel::let_go;
use crate::number;
use crate::store::{self, State};
use crate::unpaid::ToPay;

const CALLER: Caller = Caller::system("finish_orders");

/// Asks for the payment of an own order, and finishes the order if there is a result. It never pays twice, so it can be sent as often
/// as needed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PayOrder {
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
}

/// What the buyer sees after paying.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct PaidOrder {
    pub id: i64,
    pub number: String,
    pub state: State,
    /// Why the payment was declined.
    pub reason: Option<Reason>,
    /// Where the buyer must confirm the payment.
    pub url: Option<String>,
    /// How the buyer pays without a company.
    pub to_pay: Option<ToPay>,
}

/// Finishes an order with what is known about its payment. It comes only from this file, and only after the caller was checked.
pub struct FinishOrder {
    order: i64,
    /// `None` if it costs nothing. A final result never changes again, so it cannot be old.
    payment: Option<Payment>,
}

impl Prepare for PayOrder {
    type Command = FinishOrder;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<FinishOrder, CommandError> {
        let number = number::read(&self.number);
        let found = store::payment_of(database.read(), &number, &caller.to_string()).await?;
        let (order, id) = found.ok_or(CommandError::NotFound("order"))?;
        ask(database, order, id).await
    }
}

/// Asks the provider for this payment of an order. It takes up to 20 seconds, so never call it inside a transaction.
pub(crate) async fn ask(
    database: &Database,
    order: i64,
    payment: Option<i64>,
) -> Result<FinishOrder, CommandError> {
    let payment = match payment {
        Some(id) => Some(settle(database, id).await?),
        None => None,
    };
    Ok(FinishOrder { order, payment })
}

impl Command for FinishOrder {
    const NAME: &'static str = "sales.finish";
    const ACCESS: Access = Access::Public;
    type Output = PaidOrder;

    async fn run(&self, tx: &mut Tx) -> Result<PaidOrder, CommandError> {
        // Whoever comes second waits here, and then finds a finished order.
        let found = store::lock(tx.db(), self.order).await?;
        let locked = found.ok_or(CommandError::NotFound("order"))?;
        let old = locked.state;
        let payment = self.payment.as_ref();
        let result = payment.map(|payment| payment.state);
        let new = match (old, result) {
            (State::Pending, Some(result)) if result.lets_ship() => State::Confirmed,
            (State::Pending, Some(Paid::Declined)) => State::Cancelled,
            _ => old,
        };
        if new == old {
            tx.nothing_to_record();
        } else {
            let is_cancelled = new == State::Cancelled;
            if is_cancelled {
                let_go(tx, self.order).await?;
            }
            let reason = is_cancelled.then_some("payment_declined");
            store::finish(tx.db(), self.order, new, reason).await?;
            tx.record(ORDER, self.order, new.word());
        }
        Ok(PaidOrder {
            id: self.order,
            number: number::show(&locked.number),
            state: new,
            reason: payment.and_then(|payment| payment.reason),
            // Nobody confirms the payment of a cancelled order.
            url: payment
                .filter(|_| new != State::Cancelled)
                .and_then(|payment| payment.url.clone()),
            to_pay: payment.and_then(|payment| ToPay::of(payment, &payment.time_zone)),
        })
    }
}

/// For buyers who have closed the page. It only adds jobs, so an order that cannot be finished does not stop the others.
pub(crate) struct FollowPayments;

impl Follow for FollowPayments {
    const NAME: &'static str = "sales.payments";
    const KINDS: &'static [&'static str] = &[PAYMENT];
    type Update = AddJobs;

    fn update(changes: &[Change]) -> AddJobs {
        let is_result =
            |change: &&Change| matches!(&*change.action, "approved" | "declined" | "received");
        let payments = changes.iter().filter(is_result);
        AddJobs {
            payments: payments.map(|change| change.record_id).collect(),
        }
    }

    /// Finishes the orders whose payment had its result before.
    async fn build(database: &Database) -> Result<(), CommandError> {
        let mut after = 0;
        loop {
            let page = store::pending(database.read(), after).await?;
            let Some(last) = page.last() else {
                return Ok(());
            };
            after = *last;
            let mut payments = Vec::new();
            for id in page {
                if payment(database, id).await?.state.is_final() {
                    payments.push(id);
                }
            }
            database.execute(&CALLER, &AddJobs { payments }).await?;
        }
    }
}

/// Adds a job for each pending order of these payments.
pub(crate) struct AddJobs {
    payments: Vec<i64>,
}

impl Command for AddJobs {
    const NAME: &'static str = "sales.add_jobs";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        for order in store::orders_of(tx.db(), &self.payments).await? {
            tx.add_job(&FinishJob { order }).await?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct FinishJob {
    order: i64,
}

impl Job for FinishJob {
    const NAME: &'static str = "sales.finish";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let id = store::payment_of_order(database.read(), self.order).await?;
        let id = id.ok_or(CommandError::NotFound("order"))?;
        let payment = payment(database, id).await?;
        if !payment.state.is_final() {
            // This connection can be a little behind the change log one day.
            return Err(CommandError::Temporary(Temporary::Busy));
        }
        let finish = FinishOrder {
            order: self.order,
            payment: Some(payment),
        };
        work.finish_with(&finish).await?;
        Ok(())
    }
}
