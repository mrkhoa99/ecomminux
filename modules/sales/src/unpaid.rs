//! Orders that are paid later.

use ecomminux_kernel::api::{LocalTime, Page, PageRequest, Read, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::Amount;
use payment::api::{Later, Payment, payment, unpaid};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::ORDER;
use crate::queries::NoInput;
use crate::store::{self, Order, OrderSummary};

/// What a buyer still has to pay without a company.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct ToPay {
    pub later: Later,
    pub amount: Amount,
    /// Such as the bank account.
    pub instructions: Option<String>,
    /// After that, the order is cancelled. Only for a transfer.
    pub until: Option<Time>,
    /// In the time zone of the order.
    pub until_local: Option<LocalTime>,
}

impl ToPay {
    pub(crate) fn of(payment: &Payment, zone: &TimeZone) -> Option<Self> {
        Some(Self {
            later: payment.later.filter(|_| !payment.state.is_final())?,
            amount: payment.amount,
            instructions: payment.instructions.clone(),
            until: payment.until,
            until_local: payment.until.map(|until| until.local(zone)),
        })
    }
}

/// An order for its buyer.
#[derive(Serialize, JsonSchema)]
pub(crate) struct WithToPay {
    #[serde(flatten)]
    order: Order,
    to_pay: Option<ToPay>,
}

pub(crate) async fn with_to_pay(
    database: &Database,
    order: Order,
) -> Result<WithToPay, CommandError> {
    let to_pay = match order.summary.payment {
        Some(id) => ToPay::of(&payment(database, id).await?, &order.summary.time_zone),
        None => None,
    };
    Ok(WithToPay { order, to_pay })
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct UnpaidOrder {
    #[serde(flatten)]
    order: OrderSummary,
    payment_now: Payment,
}

/// The oldest payment first.
pub(crate) async fn list_unpaid(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<UnpaidOrder>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let payments = unpaid(&read.database, ORDER, after, limit).await?;
    let ids: Vec<_> = payments.iter().map(|payment| payment.id).collect();
    let mut orders = store::by_payments(read.database.read(), &ids).await?;
    let found = payments.into_iter().map(|payment_now| {
        // Both are saved together, so each payment has its order.
        let order = orders.remove(&payment_now.id);
        let order = order.ok_or_else(|| CommandError::internal("a payment without its order"))?;
        Ok(UnpaidOrder { order, payment_now })
    });
    let found = found.collect::<Result<_, CommandError>>()?;
    Ok(Page::new(found, &page, |one: &UnpaidOrder| {
        one.payment_now.id
    }))
}
