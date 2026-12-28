//! A provider that takes no money. The token says what happens.

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::Message;
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use serde::Deserialize;

use crate::api::EDIT;
use crate::notice::{About, Notice};
use crate::provider::{Answer, Answering, Ask, MoveAnswer, MoveAsk, Provider, Reason};
use crate::store;

const CALLER: Caller = Caller::system("test_provider");

/// Longer than the shop waits.
const NEVER: Duration = Duration::from_secs(60);

pub(crate) struct TestProvider {
    /// Then the money must be taken after the payment is approved.
    pub(crate) holds_first: bool,
}

/// Such as `{"reference": "test_..."}`.
#[derive(Deserialize)]
struct TestNotice {
    reference: String,
}

/// Remembers a payment, as the computer of a real provider does.
struct Remember<'a>(&'a Ask);

impl Command for Remember<'_> {
    const NAME: &'static str = "payment.remember_test";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        store::remember_test(tx.db(), self.0).await
    }
}

fn answer(ask: &Ask) -> Answer {
    let reference = format!("test_{}", ask.key);
    let reason = match ask.token.reveal() {
        "approve" | "timeout" | "confirm" => {
            let amount = ask.amount;
            return Answer::Approved { reference, amount };
        }
        "decline" => Reason::Declined,
        "not_enough_money" => Reason::NotEnoughMoney,
        "expired" => Reason::Expired,
        _ => Reason::WrongDetails,
    };
    let reference = Some(reference);
    Answer::Declined { reference, reason }
}

impl Provider for TestProvider {
    fn code(&self) -> &'static str {
        match self.holds_first {
            true => "test_hold",
            false => "test",
        }
    }

    fn description(&self) -> &'static str {
        match self.holds_first {
            true => "Takes no money. For trying to capture it later",
            false => "Takes no money. For trying the shop",
        }
    }

    fn is_test(&self) -> bool {
        true
    }

    fn pay<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        Box::pin(async move {
            database.execute(&CALLER, &Remember(ask)).await?;
            match ask.token.reveal() {
                "timeout" => {
                    tokio::time::sleep(NEVER).await;
                    Err(CommandError::Temporary(Temporary::Outside))
                }
                "confirm" => {
                    let reference = format!("test_{}", ask.key);
                    let url = None;
                    Ok(Answer::Waiting { reference, url })
                }
                _ => Ok(answer(ask)),
            }
        })
    }

    fn find<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async move {
            let is_known = store::is_known_test(database.read(), &ask.key).await?;
            Ok(is_known.then(|| answer(ask)))
        })
    }

    fn holds_first(&self) -> bool {
        self.holds_first
    }

    fn can_refund(&self) -> bool {
        true
    }

    /// There is no money, so doing it twice does no harm, and it needs no memory.
    fn move_money<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        let (reference, amount) = (format!("test_{}", ask.key), ask.amount);
        Box::pin(async move { Ok(MoveAnswer::Done { reference, amount }) })
    }

    fn find_move<'a>(
        &'a self,
        _: &'a Database,
        _: &'a MoveAsk,
    ) -> Answering<'a, Option<MoveAnswer>> {
        Box::pin(async { Ok(None) })
    }

    /// Without a signature, because it takes no money. A real provider must check one.
    fn notice(&self, message: &Message) -> Notice {
        match serde_json::from_slice(message.body()) {
            Ok(TestNotice { reference }) => Notice::About(vec![About::Reference(reference)]),
            Err(_) => Notice::NotGenuine,
        }
    }
}
