//! Ways to pay without a company: the shop learns from staff that the money is there.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Tx};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{PAYMENT, RECEIVE};
use crate::provider::{Answer, Answering, Ask, Provider};
use crate::settle::is_reference;
use crate::store::{self, Payment, State};

/// When the buyer pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Later {
    /// At the door. The goods are sent before.
    OnDelivery,
    /// Before the goods are sent, and within some days.
    Transfer,
}

/// One of the two providers that the shop always has.
pub(crate) struct Offline {
    pub(crate) code: &'static str,
    pub(crate) description: &'static str,
    pub(crate) later: Later,
}

pub(crate) const OFFLINE: [Offline; 2] = [
    Offline {
        code: "cash_on_delivery",
        description: "The buyer pays at the door. Staff mark the money as received",
        later: Later::OnDelivery,
    },
    Offline {
        code: "bank_transfer",
        description: "The buyer sends the money to a bank account. Staff mark it as received",
        later: Later::Transfer,
    },
];

fn nobody<T>() -> Result<T, CommandError> {
    let text = "nobody can be asked for a payment that comes later";
    Err(CommandError::internal(text))
}

impl Provider for Offline {
    fn code(&self) -> &'static str {
        self.code
    }

    fn description(&self) -> &'static str {
        self.description
    }

    fn later(&self) -> Option<Later> {
        Some(self.later)
    }

    fn pay<'a>(&'a self, _: &'a Database, _: &'a Ask) -> Answering<'a, Answer> {
        Box::pin(async { nobody() })
    }

    fn find<'a>(&'a self, _: &'a Database, _: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async { nobody() })
    }
}

/// Staff have the money of a payment that comes later.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReceivePayment {
    pub payment: i64,
    /// What has arrived. It must be the exact amount.
    pub amount: Amount,
    /// Where to find it, such as the line in the bank account. Another one for each payment of a provider.
    pub reference: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Received {
    pub id: i64,
}

impl Command for ReceivePayment {
    const NAME: &'static str = "payment.receive";
    const ACCESS: Access = Access::Needs(&RECEIVE);
    type Output = Received;

    async fn run(&self, tx: &mut Tx) -> Result<Received, CommandError> {
        // The end of the time needs the same lock, so only one of the two happens.
        let found = store::lock(tx.db(), self.payment).await?;
        let old = found.ok_or(CommandError::NotFound("payment"))?.payment;
        let problem = match (old.later, old.state) {
            (None, _) => Some("a company takes this payment, so only its answer counts"),
            _ if old.cancelled_at.is_some() && old.state != State::Received => {
                Some("this payment is cancelled, so send the money back")
            }
            (_, State::Received) => Some("this payment is received already"),
            (_, State::ToCollect | State::Waiting) => None,
            _ => Some("the time for this payment is over"),
        };
        if let Some(problem) = problem {
            return Err(CommandError::Conflict(problem));
        }
        let mut problems = Problems::default();
        let message = format!("The buyer must pay {}", old.amount);
        problems.check(self.amount == old.amount, "amount", "wrong", &message);
        let reference = self.reference.as_ref().map(|text| text.trim().to_owned());
        if let Some(reference) = &reference {
            let message = "Enter 1 to 200 characters";
            let is_valid = is_reference(reference);
            problems.check(is_valid, "reference", "invalid", message);
            let is_free = !is_valid || !store::has_other(tx.db(), &old, reference).await?;
            let message = "Another payment has this reference already";
            problems.check(is_free, "reference", "taken", message);
        }
        problems.into_result()?;
        let new = Payment {
            state: State::Received,
            reference,
            ..old
        };
        store::save_state(tx.db(), &new).await?;
        tx.record(PAYMENT, new.id, "received");
        Ok(Received { id: new.id })
    }
}
