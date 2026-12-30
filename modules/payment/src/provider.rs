//! The contract for companies that take the money, and the list of those in the project.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use ecomminux_kernel::api::Message;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::hook::{AdjustPlace, Hook, Hooks};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::later::{Later, OFFLINE};
use crate::moves::MoveKind;
use crate::notice::Notice;
use crate::test_provider::TestProvider;

/// Is private, so that [`add_provider`] is the only way in.
pub(crate) const PROVIDERS: AdjustPlace<(), Providers> = AdjustPlace::new(
    "payment.providers",
    "Adds companies that take payments",
    |(), _| true,
);

/// A text from a provider that stands for a card or an account. Only the provider can use it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Token(String);

impl Token {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// For the provider. Do not write it to a log.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(hidden)")
    }
}

/// What a provider gets.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Ask {
    /// The idempotency key: a UUID that is the same in every request for this payment.
    pub key: String,
    pub amount: Amount,
    pub token: Token,
    /// What it is for, such as `sales.order/12`. `None` for a trial.
    pub purpose: Option<String>,
}

/// What a provider says. Everything else is an error, and the shop asks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The provider holds this amount for the shop.
    Approved { reference: String, amount: Amount },
    /// It is certain that no money was taken, and that none will be.
    Declined {
        reference: Option<String>,
        reason: Reason,
    },
    /// The buyer must do something, or the provider needs more time.
    Waiting {
        reference: String,
        /// Where the buyer confirms the payment. It begins with `https://`.
        url: Option<String>,
    },
}

/// What a provider gets to take money that it holds, to let it go, or to give money back.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct MoveAsk {
    /// The idempotency key: a UUID that is the same in every request for this move.
    pub key: String,
    pub kind: MoveKind,
    pub amount: Amount,
    /// The [`key`](Ask::key) of the payment.
    pub payment_key: String,
    /// The name of the payment at the provider.
    pub payment_reference: String,
    /// All of it, also if this move is only for a part.
    pub payment_amount: Amount,
}

/// What a provider says about a move. Everything else is an error, and the shop asks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveAnswer {
    /// The provider has accepted it for certain. The bank of the buyer can still need some days.
    Done { reference: String, amount: Amount },
    /// The provider needs more time.
    Waiting { reference: String },
    /// It is certain that no money has moved, and that none will. For a release: the money is still held, or was taken. If the
    /// provider holds nothing any more, the answer is [`Done`](Self::Done).
    Refused,
}

/// Why a payment was declined. A buyer may see it, so a suspicion of fraud is only `Declined`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[schemars(rename = "PaymentReason")]
pub enum Reason {
    Declined,
    NotEnoughMoney,
    WrongDetails,
    /// The card has expired.
    Expired,
    /// The buyer did not confirm it at the bank.
    NotConfirmed,
    /// A transfer did not come in time.
    NotPaid,
    /// The shop does not want the money any more.
    Cancelled,
}

/// The future of a [`Provider`].
pub type Answering<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

/// A company that takes the money. Neither function runs inside a transaction. After 20 seconds, they are stopped.
pub trait Provider: Send + Sync {
    /// 1 to 40 lowercase letters, digits or underscores. It is saved with each payment, so do not change it later.
    fn code(&self) -> &'static str;

    /// For staff.
    fn description(&self) -> &'static str;

    /// Does it take no real money?
    fn is_test(&self) -> bool {
        false
    }

    /// Does the money come later, without this provider? Then nobody calls the two functions below, and staff mark the money as received.
    fn later(&self) -> Option<Later> {
        None
    }

    /// Asks for the money. The same [`key`](Ask::key) must never pay twice, also if two requests arrive at the same moment. Return
    /// an error if the result is not certain, for example without an answer.
    fn pay<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Answer>;

    /// What became of the payment with this [`key`](Ask::key). `None` only if the provider has never heard of it: then
    /// the shop sends it again.
    fn find<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>>;

    /// Does [`Approved`](Answer::Approved) only mean that the money is held? Then staff take it later with
    /// [`move_money`](Self::move_money), or the shop lets it go. It is saved with each new payment.
    fn holds_first(&self) -> bool {
        false
    }

    /// Can it give money back? If not, refunds are refused at once.
    fn can_refund(&self) -> bool {
        false
    }

    /// Takes money that is held, lets it go, or gives money back. The same [`key`](MoveAsk::key) must never move
    /// money twice. Return an error if the result is not certain.
    fn move_money<'a>(&'a self, _: &'a Database, _: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        Box::pin(async { cannot_move() })
    }

    /// What became of the move with this [`key`](MoveAsk::key). `None` only if the provider has never
    /// heard of it: then the shop sends it again.
    fn find_move<'a>(
        &'a self,
        _: &'a Database,
        _: &'a MoveAsk,
    ) -> Answering<'a, Option<MoveAnswer>> {
        Box::pin(async { cannot_move() })
    }

    /// Reads a message that the company has sent to `/v1/payment/notices/{code}`. Check its
    /// signature first, with the exact bytes, and in a time that does not depend on where it
    /// differs. Then name the payments. What the message says about them does not count: the shop
    /// calls [`find`](Self::find) a moment later. Do not ask anybody here.
    fn notice(&self, _: &Message) -> Notice {
        Notice::NotSupported
    }
}

fn cannot_move<T>() -> Result<T, CommandError> {
    let text = "this payment provider can neither take held money nor refund";
    Err(CommandError::internal(text))
}

/// All providers of the project.
#[derive(Clone)]
pub struct Providers(Vec<Arc<dyn Provider>>);

impl Providers {
    pub fn find(&self, code: &str) -> Option<&Arc<dyn Provider>> {
        self.iter().find(|one| one.code() == code)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn Provider>> {
        self.0.iter()
    }

    fn add(mut self, provider: Arc<dyn Provider>) -> Result<Self, CommandError> {
        let code = provider.code();
        if !is_code(code) {
            let text = format!("the payment provider {code:?} has a wrong code");
            return Err(CommandError::internal(text));
        }
        if self.find(code).is_some() {
            let text = format!("the payment provider {code:?} exists already");
            return Err(CommandError::internal(text));
        }
        self.0.push(provider);
        Ok(self)
    }
}

fn is_code(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=40).contains(&text.len()) && text.chars().all(is_allowed)
}

/// Adds a provider to the project. Put the result in the list of [`Module::hooks`].
///
/// [`Module::hooks`]: ecomminux_kernel::Module::hooks
pub fn add_provider(provider: Arc<dyn Provider>) -> Hook {
    Hook::adjust(&PROVIDERS, move |(), all: Providers| {
        all.add(Arc::clone(&provider))
    })
}

/// The two test providers, those for paying later, and those of other modules. `hooks` comes from a command or a read.
pub fn providers(hooks: &Hooks) -> Result<Providers, CommandError> {
    let mut own: Vec<Arc<dyn Provider>> = vec![
        Arc::new(TestProvider { holds_first: false }),
        Arc::new(TestProvider { holds_first: true }),
    ];
    own.extend(OFFLINE.map(|one| Arc::new(one) as Arc<dyn Provider>));
    PROVIDERS.run(hooks, &(), Providers(own))
}
