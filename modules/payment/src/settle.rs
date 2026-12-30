//! The way of a payment: save it, ask the provider without a transaction, and save the answer.

use std::sync::Arc;
use std::time::Duration;

use catalog::api::{market_time_zone, markets};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, PAYMENT};
use crate::cancel::go_on;
use crate::later::Later;
use crate::provider::{Answer, Ask, Provider, Reason, Token, providers};
use crate::store::{self, Known, NewRow, Payment, State};

const CALLER: Caller = Caller::system("payment");

/// How long a provider may take.
const WITHIN: Duration = Duration::from_secs(20);

/// Nobody else asks for this time. It is longer than [`WITHIN`], so it only counts after a crash.
const BUSY: Duration = Duration::from_secs(30);

/// Who has started the payment usually finishes it before this.
const JOB_AFTER: Duration = Duration::from_secs(60);

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

const LONGEST_PURPOSE: usize = 200;
const LONGEST_TOKEN: usize = 500;
const LONGEST_REFERENCE: usize = 200;
const LONGEST_URL: usize = 2000;

/// A payment for something in another module.
#[derive(Clone, Debug)]
pub struct NewPayment {
    /// What it is for: the kind in the change log and the ID, such as `sales.order/12`. Up to 200 characters.
    pub purpose: String,
    pub market: i64,
    /// A provider that the market offers.
    pub provider: String,
    /// Not needed if the money comes later.
    pub token: Option<Token>,
    /// Above zero, in the currency of the market.
    pub amount: Amount,
    /// Is everything brought to the door? Otherwise nobody can collect the money there.
    pub is_shipped: bool,
    /// In which the times of the payment are shown, such as that of the order.
    pub time_zone: TimeZone,
}

/// Tries a payment without an order. It works only with a provider that takes no money. A worker asks the provider a moment later.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TryPayment {
    pub market: i64,
    pub provider: String,
    pub token: Token,
    pub amount: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Trial {
    /// Of the payment.
    pub id: i64,
}

/// Finishes a payment that is still open.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct FinishPayment {
    pub(crate) payment: i64,
}

pub(crate) fn is_reference(text: &str) -> bool {
    (1..=LONGEST_REFERENCE).contains(&text.chars().count()) && !text.contains(char::is_control)
}

/// Real card numbers must never reach the shop. A client that sends one has a mistake.
fn is_card_number(text: &str) -> bool {
    let digits = text.chars().filter(|c| !matches!(c, ' ' | '-'));
    let Some(digits) = digits.map(|c| c.to_digit(10)).collect::<Option<Vec<_>>>() else {
        return false;
    };
    // The check digit: every second digit from the end counts twice.
    let sum = digits.iter().rev().enumerate().map(|(place, digit)| {
        let digit = digit * if place % 2 == 1 { 2 } else { 1 };
        digit / 10 + digit % 10
    });
    (12..=19).contains(&digits.len()) && sum.sum::<u32>() % 10 == 0
}

fn check_token(token: &Token, problems: &mut Problems) {
    let text = token.reveal();
    let is_valid =
        (1..=LONGEST_TOKEN).contains(&text.chars().count()) && !text.contains(char::is_control);
    if !is_valid {
        let message = "Send 1 to 500 characters from the provider";
        problems.add("token", "invalid", message);
    } else if is_card_number(text) {
        let message = "Never send a card number to the shop. Send the token of the provider";
        problems.add("token", "card_number", message);
    }
}

async fn check_amount(
    tx: &mut Tx,
    market: i64,
    amount: Amount,
    problems: &mut Problems,
) -> Result<(), CommandError> {
    let all = markets(tx.db()).await?;
    match all.iter().find(|known| known.id == market) {
        None => problems.add("market", "unknown", "This market does not exist"),
        Some(market) if market.currency != amount.currency() => {
            let message = "Send an amount in the currency of the market";
            problems.add("amount", "wrong_currency", message);
        }
        Some(_) => {}
    }
    let message = "Send an amount above zero";
    problems.check(amount.minor() > 0, "amount", "invalid", message);
    Ok(())
}

/// Saves a payment, and the job that finishes it after this pause if nobody else does.
async fn save_new(
    tx: &mut Tx,
    new: &NewRow<'_>,
    pause: Option<Duration>,
) -> Result<Payment, CommandError> {
    let added = store::add(tx.db(), new).await?;
    let id = added.ok_or(CommandError::Conflict(
        "there is a payment for this already",
    ))?;
    tx.record(PAYMENT, id, "created");
    if let Some(pause) = pause {
        tx.add_job_after(&FinishPayment { payment: id }, pause)
            .await?;
    }
    let saved = store::lock(tx.db(), id).await?;
    Ok(saved.ok_or(CommandError::NotFound("payment"))?.payment)
}

pub(crate) async fn start(tx: &mut Tx, new: &NewPayment) -> Result<Payment, CommandError> {
    if !(1..=LONGEST_PURPOSE).contains(&new.purpose.chars().count()) {
        let text = "the purpose of a payment has 1 to 200 characters";
        return Err(CommandError::internal(text));
    }
    let mut problems = Problems::default();
    let known = providers(tx.hooks())?;
    let provider = known.find(&new.provider);
    let offered = store::market(tx.db(), new.market).await?;
    let mut offered = offered.into_iter().flat_map(|(_, methods)| methods);
    let method = offered.find(|method| method.provider == new.provider);
    let provider = provider.filter(|_| method.is_some());
    let later = provider.and_then(|provider| provider.later());
    let message = "This payment method is not offered";
    problems.check(provider.is_some(), "provider", "not_offered", message);
    check_amount(tx, new.market, new.amount, &mut problems).await?;
    let is_possible = later != Some(Later::OnDelivery) || new.is_shipped;
    let message = "Not everything here is brought to the door, so it cannot be paid there";
    problems.check(is_possible, "provider", "not_shipped", message);
    // A token that nobody needs is not saved.
    let token = new.token.as_ref().filter(|_| later.is_none());
    match token {
        Some(token) => check_token(token, &mut problems),
        None if provider.is_some() && later.is_none() => {
            problems.add("token", "required", "This payment method needs a token");
        }
        None => {}
    }
    problems.into_result()?;
    let method = method.filter(|_| later.is_some());
    let days = method.as_ref().and_then(|method| method.days);
    // Nobody can be asked for cash. For a transfer, somebody has to look at the end of its time.
    let pause = match later {
        None => Some(JOB_AFTER),
        Some(Later::OnDelivery) => None,
        Some(Later::Transfer) => {
            let days = days.and_then(|days| u32::try_from(days).ok());
            let days = days.ok_or_else(|| CommandError::internal("a transfer without days"))?;
            Some(DAY * days + JOB_AFTER)
        }
    };
    let row = NewRow {
        purpose: Some(&new.purpose),
        market: new.market,
        provider: &new.provider,
        test: provider.is_some_and(|provider| provider.is_test()),
        holds_first: later.is_none() && provider.is_some_and(|provider| provider.holds_first()),
        amount: new.amount,
        token,
        later,
        instructions: method
            .as_ref()
            .and_then(|method| method.instructions.as_deref()),
        days,
        time_zone: &new.time_zone,
    };
    save_new(tx, &row, pause).await
}

impl Command for TryPayment {
    const NAME: &'static str = "payment.try";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Trial;

    async fn run(&self, tx: &mut Tx) -> Result<Trial, CommandError> {
        let mut problems = Problems::default();
        let all = providers(tx.hooks())?;
        let provider = all.find(&self.provider);
        match provider {
            None => {
                let message = "The shop does not have this provider";
                problems.add("provider", "unknown", message);
            }
            // It would take money for nothing.
            Some(provider) if !provider.is_test() => {
                let message = "Only a provider that takes no money can be tried";
                problems.add("provider", "not_a_test", message);
            }
            Some(_) => {}
        }
        check_amount(tx, self.market, self.amount, &mut problems).await?;
        check_token(&self.token, &mut problems);
        problems.into_result()?;
        let row = NewRow {
            purpose: None,
            market: self.market,
            provider: &self.provider,
            test: true,
            holds_first: provider.is_some_and(|provider| provider.holds_first()),
            amount: self.amount,
            token: Some(&self.token),
            later: None,
            instructions: None,
            days: None,
            time_zone: &market_time_zone(tx.db(), self.market).await?,
        };
        let payment = save_new(tx, &row, Some(Duration::ZERO)).await?;
        Ok(Trial { id: payment.id })
    }
}

/// Marks a payment before the provider is asked. After a crash, the shop then knows that the money may be gone.
struct Begin {
    payment: i64,
}

/// What to do if the provider has never heard of a payment.
#[derive(Clone, Copy)]
enum End {
    /// Send it again.
    Send,
    /// It is cancelled, but the last request may still be on its way.
    Wait,
    /// It is cancelled, and nothing can come any more.
    Decline,
}

enum Begun {
    /// There is a result already, or somebody else asks the provider at this moment.
    Nothing(Box<Payment>),
    Question {
        provider: Arc<dyn Provider>,
        ask: Ask,
        /// Before this question.
        state: State,
        /// With this question. It proves who has marked the payment.
        tries: i32,
        /// How many notices have come before this question.
        notices: i64,
        end: End,
    },
}

impl Command for Begin {
    const NAME: &'static str = "payment.begin";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Begun;

    async fn run(&self, tx: &mut Tx) -> Result<Begun, CommandError> {
        tx.nothing_to_record();
        let found = store::lock(tx.db(), self.payment).await?;
        let known = found.ok_or(CommandError::NotFound("payment"))?;
        let state = known.payment.state;
        if known.is_over {
            let ended = end_time(tx, known.payment).await?;
            return Ok(Begun::Nothing(Box::new(ended)));
        }
        // A payment that comes later has none.
        let Some(token) = known.token.filter(|_| !known.is_busy) else {
            return Ok(Begun::Nothing(Box::new(known.payment)));
        };
        let all = providers(tx.hooks())?;
        let code = &known.payment.provider;
        let provider = all.find(code).ok_or_else(|| {
            CommandError::internal(format!("no module has the payment provider {code}"))
        })?;
        let next = if state == State::New {
            State::Sent
        } else {
            state
        };
        store::mark_sent(tx.db(), self.payment, next, BUSY).await?;
        Ok(Begun::Question {
            provider: Arc::clone(provider),
            ask: Ask {
                key: known.key,
                amount: known.payment.amount,
                token,
                purpose: known.payment.purpose,
            },
            state,
            tries: known.tries + 1,
            notices: known.notices,
            end: match known.payment.cancelled_at {
                None => End::Send,
                Some(_) if known.is_long_cancelled => End::Decline,
                Some(_) => End::Wait,
            },
        })
    }
}

/// A transfer did not come in time. Staff need the same lock, so either they or this gives the result.
async fn end_time(tx: &mut Tx, old: Payment) -> Result<Payment, CommandError> {
    let new = Payment {
        state: State::Declined,
        reason: Some(Reason::NotPaid),
        ..old
    };
    store::save_state(tx.db(), &new).await?;
    tx.record(PAYMENT, new.id, "declined");
    Ok(new)
}

/// Saves what the provider has said.
struct SaveAnswer {
    payment: i64,
    tries: i32,
    /// Before the question. A notice that has come later may know more than the answer.
    notices: i64,
    /// `None` without an answer.
    answer: Option<Answer>,
}

impl Command for SaveAnswer {
    const NAME: &'static str = "payment.save_answer";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Payment;

    async fn run(&self, tx: &mut Tx) -> Result<Payment, CommandError> {
        tx.nothing_to_record();
        let found = store::lock(tx.db(), self.payment).await?;
        let Known { payment, .. } = found.ok_or(CommandError::NotFound("payment"))?;
        let Some(answer) = &self.answer else {
            store::end_busy(tx.db(), payment.id, self.tries).await?;
            return Ok(payment);
        };
        let new = changed(&payment, answer);
        if payment.state.is_final() {
            // A late "waiting" is only slow. Another reference means that the buyer has paid twice.
            let is_same = (new.state, &new.reference) == (payment.state, &payment.reference);
            if new.state.is_final() && !is_same {
                let (id, was, says) = (payment.id, payment.state, new.state);
                tracing::error!(
                    payment = id,
                    ?was,
                    ?says,
                    "a payment provider gives another result than before, so a person must look at this payment"
                );
            }
            return Ok(payment);
        }
        let other = match &new.reference {
            Some(reference) => store::has_other(tx.db(), &payment, reference).await?,
            None => false,
        };
        let problem = if other {
            Some("the reference of another payment")
        } else {
            mistake(answer, &payment)
        };
        if let Some(problem) = problem {
            let (id, provider) = (payment.id, &payment.provider);
            tracing::error!(
                payment = id,
                provider,
                problem,
                "the answer of a payment provider is wrong"
            );
            store::end_busy(tx.db(), payment.id, self.tries).await?;
            return Ok(payment);
        }
        store::save_state(tx.db(), &new).await?;
        store::end_notice(tx.db(), payment.id, self.notices).await?;
        if new.state != payment.state {
            let action = match new.state {
                State::Approved => "approved",
                State::Declined => "declined",
                _ => "waiting",
            };
            tx.record(PAYMENT, payment.id, action);
        }
        if new.state.is_final() {
            // The payment may be cancelled already.
            go_on(tx, payment.id, true).await?;
        }
        let saved = store::lock(tx.db(), payment.id).await?;
        Ok(saved.map_or(new, |known| known.payment))
    }
}

/// The payment after this answer.
fn changed(old: &Payment, answer: &Answer) -> Payment {
    let mut new = old.clone();
    new.url = None;
    match answer {
        Answer::Approved { reference, .. } => {
            new.state = State::Approved;
            new.reference = Some(reference.clone());
        }
        Answer::Declined { reference, reason } => {
            new.state = State::Declined;
            new.reason = Some(*reason);
            if reference.is_some() {
                new.reference.clone_from(reference);
            }
        }
        Answer::Waiting { reference, url } => {
            new.state = State::Waiting;
            new.reference = Some(reference.clone());
            new.url.clone_from(url);
        }
    }
    new
}

/// What is wrong with an answer.
fn mistake(answer: &Answer, payment: &Payment) -> Option<&'static str> {
    let (reference, url, amount) = match answer {
        Answer::Approved { reference, amount } => (Some(reference), None, Some(amount)),
        Answer::Declined { reference, .. } => (reference.as_ref(), None, None),
        Answer::Waiting { reference, url } => (Some(reference), url.as_ref(), None),
    };
    let is_url = |text: &String| {
        let is_plain = !text.contains(|c: char| c.is_control() || c.is_whitespace());
        text.starts_with("https://") && text.len() <= LONGEST_URL && is_plain
    };
    if amount.is_some_and(|amount| *amount != payment.amount) {
        Some("another amount")
    } else if !reference.is_none_or(|text| is_reference(text)) {
        Some("a reference that is empty, too long or not plain text")
    } else if !url.is_none_or(is_url) {
        Some("an address for the buyer that is not https or too long")
    } else if reference.is_some_and(|new| payment.reference.as_ref().is_some_and(|old| old != new))
    {
        Some("another reference than before")
    } else {
        None
    }
}

/// `find` comes first if the provider may know the payment. A payment that it did know is never sent again.
async fn ask_provider(
    database: &Database,
    provider: &dyn Provider,
    ask: &Ask,
    state: State,
    end: End,
) -> Result<Answer, CommandError> {
    if state != State::New {
        if let Some(answer) = provider.find(database, ask).await? {
            return Ok(answer);
        }
        if state != State::Sent {
            let text = "the payment provider does not know a payment that it knew before";
            return Err(CommandError::internal(text));
        }
        match end {
            End::Send => {}
            End::Wait => return Err(CommandError::Temporary(Temporary::Outside)),
            End::Decline => {
                return Ok(Answer::Declined {
                    reference: None,
                    reason: Reason::Cancelled,
                });
            }
        }
    }
    provider.pay(database, ask).await
}

pub(crate) async fn settle(database: &Database, id: i64) -> Result<Payment, CommandError> {
    let begun = database.execute(&CALLER, &Begin { payment: id }).await?;
    let (provider, ask, state, tries, notices, end) = match begun {
        Begun::Nothing(payment) => return Ok(*payment),
        Begun::Question {
            provider,
            ask,
            state,
            tries,
            notices,
            end,
        } => (provider, ask, state, tries, notices, end),
    };
    let asked = tokio::time::timeout(WITHIN, ask_provider(database, &*provider, &ask, state, end));
    let asked = asked.await;
    let answer = asked.unwrap_or(Err(CommandError::Temporary(Temporary::TimeLimit)));
    let answer = answer.inspect_err(|error| {
        let provider = provider.code();
        tracing::warn!(payment = id, provider, ?error, "no result of a payment yet");
    });
    let save = SaveAnswer {
        payment: id,
        tries,
        notices,
        answer: answer.ok(),
    };
    database.execute(&CALLER, &save).await
}

impl Job for FinishPayment {
    const NAME: &'static str = "payment.finish";

    /// About a day and a half.
    const ATTEMPTS: u32 = 45;

    /// Most of them only wait for a provider.
    const AT_ONCE: u32 = 16;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let payment = settle(work.database(), self.payment).await?;
        if payment.state.is_final() {
            return Ok(());
        }
        Err(CommandError::Temporary(Temporary::Outside))
    }
}
