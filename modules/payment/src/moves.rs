//! Money that is taken or given back after a payment is approved. Each move has its own key, so that
//! it happens once.

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{LocalTime, Read, Time};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{self, CAPTURE, CAPTURED, EDIT, REFUND, REFUNDED, RELEASED};
use crate::cancel::go_on;
use crate::provider::{MoveAnswer, MoveAsk, Provider, providers};
use crate::settle::is_reference;
use crate::store::{self, Known, KnownMove, Payment, State};

const CALLER: Caller = Caller::system("payment_move");

/// The provider is stopped after this time.
const WITHIN: Duration = Duration::from_secs(20);
/// Nobody else asks the provider for this time. Longer than `WITHIN`.
const BUSY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MoveKind {
    /// The shop takes money that the provider holds.
    Capture,
    /// The buyer gets money back.
    Refund,
    /// The provider lets go of all the money that it holds, and the shop never takes it.
    Release,
}

impl MoveKind {
    /// In the change log.
    const fn record(self) -> &'static str {
        match self {
            Self::Capture => CAPTURED,
            Self::Refund => REFUNDED,
            Self::Release => RELEASED,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MoveState {
    /// The provider was not asked yet.
    New,
    /// The provider was asked, and the result is not known. The money may be gone.
    Sent,
    /// The provider needs more time.
    Waiting,
    /// The money has moved.
    Done,
    /// No money has moved, and none will.
    Refused,
}

impl MoveState {
    /// Will it never change again?
    pub const fn is_final(self) -> bool {
        matches!(self, Self::Done | Self::Refused)
    }
}

/// Money of a payment that is taken or given back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Move {
    pub id: i64,
    pub kind: MoveKind,
    pub amount: Amount,
    pub state: MoveState,
    /// The name at the provider, or what staff have entered.
    pub reference: Option<String>,
    /// Why, for staff.
    pub note: Option<String>,
    pub created_at: Time,
    /// In the time zone of the payment.
    pub created_at_local: LocalTime,
    pub changed_at: Time,
    pub changed_at_local: LocalTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedMove {
    pub id: i64,
}

/// Gives a part of a payment back, or all of it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewRefund {
    pub payment: i64,
    pub amount: Amount,
    /// Where to find money that staff have sent back by hand. Only without a company.
    pub reference: Option<String>,
    /// Why, for staff.
    pub note: Option<String>,
}

/// Takes money that the provider holds, all or a part. This is possible once.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapturePayment {
    pub payment: i64,
    pub amount: Amount,
}

/// All moves of a payment together, in the smallest unit of the currency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sums {
    pub(crate) held: i64,
    pub(crate) taken: i64,
    /// Without a result. The money may be gone.
    refunding: i64,
    refunded: i64,
}

impl Sums {
    pub(crate) fn new(known: &Known, moves: &[Move]) -> Self {
        let sum = |kind: MoveKind, is_counted: fn(MoveState) -> bool| -> i64 {
            let own = moves.iter().filter(|one| one.kind == kind);
            let counted = own.filter(|one| is_counted(one.state));
            counted.map(|one| one.amount.minor()).sum()
        };
        let is_done = |state: MoveState| state == MoveState::Done;
        let is_open = |state: MoveState| !state.is_final();
        let all = known.payment.amount.minor();
        // Taken or let go.
        let is_gone = moves
            .iter()
            .any(|one| one.kind != MoveKind::Refund && one.state != MoveState::Refused);
        let (held, taken) = match known.payment.state {
            State::Approved if known.holds_first => {
                let held = if is_gone { 0 } else { all };
                (held, sum(MoveKind::Capture, is_done))
            }
            State::Approved | State::Received => (0, all),
            _ => (0, 0),
        };
        Self {
            held,
            taken,
            refunding: sum(MoveKind::Refund, is_open),
            refunded: sum(MoveKind::Refund, is_done),
        }
    }

    pub(crate) const fn refundable(self) -> i64 {
        self.taken - self.refunding - self.refunded
    }
}

fn check_amount(amount: Amount, most: Amount, problems: &mut Problems) {
    if amount.currency() != most.currency() {
        let message = "Send an amount in the currency of the payment";
        problems.add("amount", "wrong_currency", message);
    } else if amount.minor() <= 0 {
        problems.add("amount", "invalid", "Send an amount above zero");
    } else if amount.minor() > most.minor() {
        problems.add("amount", "too_much", format!("At most {most} is left"));
    }
}

/// A text that staff have entered.
fn trimmed(text: Option<&String>, field: &str, problems: &mut Problems) -> Option<String> {
    let text = text?.trim().to_owned();
    let message = "Enter 1 to 200 characters";
    problems.check(is_reference(&text), field, "invalid", message);
    Some(text)
}

/// The payment, and all of its moves. Nobody else can add a move until the end of the command.
pub(crate) async fn lock(tx: &mut Tx, payment: i64) -> Result<(Known, Vec<Move>), CommandError> {
    let known = store::lock(tx.db(), payment).await?;
    let known = known.ok_or(CommandError::NotFound("payment"))?;
    let moves = store::moves(tx.db(), known.payment.id).await?;
    Ok((known, moves))
}

/// Can the provider of this payment give the money back?
pub(crate) fn can_refund(tx: &Tx, payment: &Payment) -> Result<bool, CommandError> {
    let all = providers(tx.hooks())?;
    let provider = all.find(&payment.provider);
    Ok(payment.later.is_none() && provider.is_some_and(|one| one.can_refund()))
}

pub(crate) async fn refund(tx: &mut Tx, new: &NewRefund) -> Result<SavedMove, CommandError> {
    let (known, moves) = lock(tx, new.payment).await?;
    let payment = &known.payment;
    let sums = Sums::new(&known, &moves);
    if sums.taken == 0 {
        let problem = "the shop has no money of this payment";
        return Err(CommandError::Conflict(problem));
    }
    let is_cancelled = payment.cancelled_at.is_some();
    let is_by_hand = !can_refund(tx, payment)?;
    // A cancelled payment stays in the list of staff until they enter what they have refunded elsewhere.
    if is_by_hand && payment.later.is_none() && !is_cancelled {
        let problem = "the shop cannot refund with this payment provider";
        return Err(CommandError::Conflict(problem));
    }
    let mut problems = Problems::default();
    let most = Amount::from_minor(sums.refundable(), payment.amount.currency());
    check_amount(new.amount, most, &mut problems);
    let reference = trimmed(new.reference.as_ref(), "reference", &mut problems);
    if let Some(reference) = &reference {
        let message = "The payment provider gives the reference";
        problems.check(is_by_hand, "reference", "not_used", message);
        let is_taken = moves
            .iter()
            .any(|one| one.reference.as_ref() == Some(reference));
        let message = "Another refund of this payment has this reference already";
        problems.check(!is_taken, "reference", "taken", message);
    }
    let note = trimmed(new.note.as_ref(), "note", &mut problems);
    problems.into_result()?;
    let row = store::NewMove {
        payment: payment.id,
        kind: MoveKind::Refund,
        amount: new.amount,
        state: if is_by_hand {
            MoveState::Done
        } else {
            MoveState::New
        },
        reference: reference.as_deref(),
        note: note.as_deref(),
    };
    let saved = add(tx, &row).await?;
    if is_cancelled {
        go_on(tx, new.payment, false).await?;
    }
    Ok(saved)
}

pub(crate) async fn add(tx: &mut Tx, row: &store::NewMove<'_>) -> Result<SavedMove, CommandError> {
    let id = store::add_move(tx.db(), row).await?;
    tx.record(row.kind.record(), id, "created");
    if row.state == MoveState::Done {
        tx.record(row.kind.record(), id, "done");
    } else {
        tx.add_job(&FinishMove { id }).await?;
    }
    Ok(SavedMove { id })
}

impl Command for NewRefund {
    const NAME: &'static str = "payment.refund";
    const ACCESS: Access = Access::Needs(&REFUND);
    type Output = SavedMove;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMove, CommandError> {
        refund(tx, self).await
    }
}

impl Command for CapturePayment {
    const NAME: &'static str = "payment.capture";
    const ACCESS: Access = Access::Needs(&CAPTURE);
    type Output = SavedMove;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMove, CommandError> {
        let (known, moves) = lock(tx, self.payment).await?;
        if known.payment.cancelled_at.is_some() {
            let problem = "this payment is cancelled, so its money must not be taken";
            return Err(CommandError::Conflict(problem));
        }
        let held = Sums::new(&known, &moves).held;
        if held == 0 {
            let problem = "no money of this payment is held";
            return Err(CommandError::Conflict(problem));
        }
        let mut problems = Problems::default();
        let most = Amount::from_minor(held, known.payment.amount.currency());
        check_amount(self.amount, most, &mut problems);
        problems.into_result()?;
        let row = store::NewMove {
            payment: self.payment,
            kind: MoveKind::Capture,
            amount: self.amount,
            state: MoveState::New,
            reference: None,
            note: None,
        };
        add(tx, &row).await
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OnePayment {
    payment: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Money {
    /// Can still be taken.
    held: Amount,
    taken: Amount,
    /// Without a result yet. It counts as refunded.
    refunding: Amount,
    refunded: Amount,
    refundable: Amount,
    /// The newest first.
    moves: Vec<Move>,
}

impl Money {
    pub(crate) fn new(known: &Known, moves: Vec<Move>) -> Self {
        let sums = Sums::new(known, &moves);
        let amount = |minor| Amount::from_minor(minor, known.payment.amount.currency());
        Self {
            held: amount(sums.held),
            taken: amount(sums.taken),
            refunding: amount(sums.refunding),
            refunded: amount(sums.refunded),
            refundable: amount(sums.refundable()),
            moves,
        }
    }
}

pub(crate) async fn money(read: Read<OnePayment>) -> Result<Money, CommandError> {
    let db = read.database.read();
    let known = store::known(db, read.input.payment).await?;
    let known = known.ok_or(CommandError::NotFound("payment"))?;
    let moves = store::moves(db, known.payment.id).await?;
    Ok(Money::new(&known, moves))
}

/// Marks a move before the provider is asked. After a crash, the shop then knows that the money may
/// be gone.
struct Begin {
    id: i64,
}

struct Question {
    provider: Arc<dyn Provider>,
    ask: MoveAsk,
    /// Before this question.
    state: MoveState,
    /// With this question. It proves who has marked the move.
    tries: i32,
}

impl Command for Begin {
    const NAME: &'static str = "payment.begin_move";
    const ACCESS: Access = Access::Needs(&EDIT);
    /// `None` if there is a result already, or somebody else asks the provider at this moment.
    type Output = Option<Question>;

    async fn run(&self, tx: &mut Tx) -> Result<Option<Question>, CommandError> {
        tx.nothing_to_record();
        let known = lock_move(tx, self.id).await?;
        let state = known.one.state;
        if state.is_final() || known.is_busy {
            return Ok(None);
        }
        let payment = store::known(tx.db(), known.payment).await?;
        let payment = payment.ok_or(CommandError::NotFound("payment"))?;
        let code = &payment.payment.provider;
        let all = providers(tx.hooks())?;
        let provider = all.find(code).ok_or_else(|| {
            CommandError::internal(format!("no module has the payment provider {code}"))
        })?;
        store::mark_move_sent(tx.db(), self.id, BUSY).await?;
        Ok(Some(Question {
            provider: Arc::clone(provider),
            ask: MoveAsk {
                key: known.key,
                kind: known.one.kind,
                amount: known.one.amount,
                payment_key: payment.key,
                payment_reference: payment.payment.reference.unwrap_or_default(),
                payment_amount: payment.payment.amount,
            },
            state,
            tries: known.tries + 1,
        }))
    }
}

async fn lock_move(tx: &mut Tx, id: i64) -> Result<KnownMove, CommandError> {
    let known = store::lock_move(tx.db(), id).await?;
    known.ok_or(CommandError::NotFound("move of money"))
}

/// Saves what the provider has said.
struct SaveAnswer {
    id: i64,
    tries: i32,
    /// `None` without an answer.
    answer: Option<MoveAnswer>,
}

impl Command for SaveAnswer {
    const NAME: &'static str = "payment.save_move";
    const ACCESS: Access = Access::Needs(&EDIT);
    /// Whether there is a result.
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let known = lock_move(tx, self.id).await?;
        let old = &known.one;
        let Some(answer) = &self.answer else {
            store::end_move_busy(tx.db(), self.id, self.tries).await?;
            return Ok(old.state.is_final());
        };
        let (state, reference) = match answer {
            MoveAnswer::Done { reference, .. } => (MoveState::Done, Some(reference)),
            MoveAnswer::Waiting { reference } => (MoveState::Waiting, Some(reference)),
            MoveAnswer::Refused => (MoveState::Refused, None),
        };
        if old.state.is_final() {
            if state.is_final() && state != old.state {
                let (was, says) = (old.state, state);
                tracing::error!(
                    id = self.id,
                    ?was,
                    ?says,
                    "a payment provider gives another result than before, so a person must look at this move of money"
                );
            }
            return Ok(true);
        }
        let is_known_elsewhere = match reference {
            Some(reference) => store::has_other_move(tx.db(), &known, reference).await?,
            None => false,
        };
        let problem = match answer {
            MoveAnswer::Done { amount, .. } if *amount != old.amount => Some("another amount"),
            _ if reference.is_some_and(|text| !is_reference(text)) => {
                Some("a reference that is empty, too long or not plain text")
            }
            _ if reference
                .is_some_and(|new| old.reference.as_ref().is_some_and(|old| old != new)) =>
            {
                Some("another reference than before")
            }
            _ if is_known_elsewhere => Some("the reference of another move of this payment"),
            _ => None,
        };
        if let Some(problem) = problem {
            tracing::error!(
                id = self.id,
                problem,
                "the answer of a payment provider about a move of money is wrong"
            );
            store::end_move_busy(tx.db(), self.id, self.tries).await?;
            return Ok(false);
        }
        store::save_move(tx.db(), self.id, state, reference.map(String::as_str)).await?;
        match state {
            MoveState::Done => tx.record(old.kind.record(), self.id, "done"),
            MoveState::Refused => tx.record(old.kind.record(), self.id, "refused"),
            _ => {}
        }
        if state.is_final() {
            // After a capture, there is money to refund or to let go.
            go_on(tx, known.payment, old.kind == MoveKind::Capture).await?;
        }
        Ok(state.is_final())
    }
}

/// `find_move` comes first if the provider may know the move. One that it did know is never sent
/// again.
async fn ask_provider(
    database: &Database,
    provider: &dyn Provider,
    ask: &MoveAsk,
    state: MoveState,
) -> Result<MoveAnswer, CommandError> {
    if state != MoveState::New {
        if let Some(answer) = provider.find_move(database, ask).await? {
            return Ok(answer);
        }
        if state != MoveState::Sent {
            let text = "the payment provider does not know a move of money that it knew before";
            return Err(CommandError::internal(text));
        }
    }
    provider.move_money(database, ask).await
}

/// Asks the provider until there is a result.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct FinishMove {
    id: i64,
}

impl Job for FinishMove {
    const NAME: &'static str = "payment.finish_move";

    /// About a day and a half.
    const ATTEMPTS: u32 = 45;

    /// Most of them only wait for a provider.
    const AT_ONCE: u32 = 16;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        match ask_once(work.database(), self.id).await? {
            Step::Finished => Ok(()),
            Step::Open | Step::Busy => Err(CommandError::Temporary(Temporary::Outside)),
        }
    }
}

/// How far a move is after a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Finished,
    Open,
    /// Somebody else asks the provider at this moment, and may crash with its question.
    Busy,
}

/// Asks the provider about a move. Never call it inside a transaction.
pub(crate) async fn ask_once(database: &Database, id: i64) -> Result<Step, CommandError> {
    let begun = database.execute(&CALLER, &Begin { id }).await?;
    let Some(question) = begun else {
        let state = api::move_state(database, id).await?;
        return Ok(match state.is_final() {
            true => Step::Finished,
            false => Step::Busy,
        });
    };
    let provider = &*question.provider;
    let asked = ask_provider(database, provider, &question.ask, question.state);
    let asked = tokio::time::timeout(WITHIN, asked).await;
    let answer = asked.unwrap_or(Err(CommandError::Temporary(Temporary::TimeLimit)));
    let answer = answer.inspect_err(|error| {
        let provider = provider.code();
        tracing::warn!(id, provider, ?error, "no result of a move of money yet");
    });
    let save = SaveAnswer {
        id,
        tries: question.tries,
        answer: answer.ok(),
    };
    Ok(match database.execute(&CALLER, &save).await? {
        true => Step::Finished,
        false => Step::Open,
    })
}
