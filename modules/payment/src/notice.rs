//! Notices: a provider says that something has happened to a payment. A notice is only a hint.
//! Anybody could send it, and it can be old, so the shop asks the provider for the result.

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::Received;
use ecomminux_kernel::command::{Command, CommandError, Problems, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::EDIT;
use crate::provider::providers;
use crate::settle::settle;
use crate::store;

const CALLER: Caller = Caller::system("payment_notice");

/// Which payment a notice is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// The [`key`](crate::api::Ask::key) that the shop has sent.
    Key(String),
    /// The name of the payment at the provider.
    Reference(String),
}

/// What a provider makes of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// This provider does not read messages.
    NotSupported,
    /// The signature is missing or wrong, or nobody can read it.
    NotGenuine,
    /// Payments that may have changed. It can be empty, for a message about something else.
    About(Vec<About>),
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneProvider {
    provider: String,
}

/// Saves that the provider must be asked, and nothing else. The company waits for the answer only for some seconds.
pub(crate) async fn take(received: Received<OneProvider>) -> Result<(), CommandError> {
    let code = received.input.provider;
    let all = providers(received.database.hooks())?;
    let notice = all.find(&code).map(|one| one.notice(&received.message));
    let about = match notice {
        None | Some(Notice::NotSupported) => return Err(CommandError::NotFound("address")),
        Some(Notice::NotGenuine) => {
            tracing::warn!(provider = code, "a payment notice is not genuine");
            let mut problems = Problems::default();
            problems.add("", "not_genuine", "This is not from the payment provider");
            return Err(CommandError::Invalid(problems));
        }
        Some(Notice::About(about)) => about,
    };
    if about.is_empty() {
        return Ok(());
    }
    let mark = MarkNoticed {
        provider: code,
        about,
    };
    received.database.execute(&CALLER, &mark).await
}

struct MarkNoticed {
    provider: String,
    about: Vec<About>,
}

/// PostgreSQL refuses the whole question if one of the keys has another form.
fn is_uuid(text: &str) -> bool {
    let is_right = |(place, c): (usize, char)| match place {
        8 | 13 | 18 | 23 => c == '-',
        _ => c.is_ascii_hexdigit(),
    };
    text.len() == 36 && text.chars().enumerate().all(is_right)
}

impl Command for MarkNoticed {
    const NAME: &'static str = "payment.notice";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let (mut keys, mut references) = (Vec::new(), Vec::new());
        for about in &self.about {
            match about {
                About::Key(key) if is_uuid(key) => keys.push(key.as_str()),
                // No text in PostgreSQL has this.
                About::Reference(name) if !name.contains('\0') => references.push(name.as_str()),
                _ => {}
            }
        }
        // Something unknown is not an error. The company would send it again for days.
        for payment in store::mark_noticed(tx.db(), &self.provider, &keys, &references).await? {
            tx.add_job(&AskAgain { payment }).await?;
        }
        Ok(())
    }
}

/// Asks the provider until its answer is newer than the last notice.
#[derive(Serialize, Deserialize)]
pub(crate) struct AskAgain {
    payment: i64,
}

impl Job for AskAgain {
    const NAME: &'static str = "payment.notice";

    /// About a day and a half, less than the time after which a new notice adds a new job.
    const ATTEMPTS: u32 = 45;

    /// Most of them only wait for a provider.
    const AT_ONCE: u32 = 16;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let payment = settle(database, self.payment).await?;
        if payment.state.is_final() || !store::is_noticed(database.read(), self.payment).await? {
            return Ok(());
        }
        Err(CommandError::Temporary(Temporary::Outside))
    }
}
