use std::time::Duration;

use catalog::api::{ChannelCode, open_market};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use ecomminux_kernel::job::{Job, Work};
use serde::{Deserialize, Serialize};

use crate::api::{ACCOUNT, MESSENGER, ResetMessage};
use crate::sign_in::{SignedIn, start};
use crate::{password, store};

/// For each account. Otherwise strangers could fill the mailbox of a customer.
const MOST_IN_AN_HOUR: i64 = 3;

/// Asks for a message with a code. The answer never says whether there is an account.
#[derive(Serialize, Deserialize)]
pub(crate) struct AskReset {
    email: String,
    channel: ChannelCode,
}

impl Command for AskReset {
    const NAME: &'static str = "customer.ask_reset";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let mut problems = Problems::default();
        let email = read_email(&self.email, &mut problems);
        problems.into_result()?;
        let open = open_market(tx.db(), &self.channel).await?;
        let Some(account) = store::lock_by_email(tx.db(), &email).await? else {
            return Ok(());
        };
        // After the lock, because a new password takes both in this order.
        store::delete_old_resets(tx.db()).await?;
        if store::resets_of_last_hour(tx.db(), account).await? >= MOST_IN_AN_HOUR {
            return Ok(());
        }
        let reset = store::add_reset(tx.db(), account, open.channel).await?;
        tx.add_job(&SendReset { reset }).await?;
        Ok(())
    }
}

/// Makes the code and sends it. The code is not in the job, because a job that fails is kept.
#[derive(Serialize, Deserialize)]
pub(crate) struct SendReset {
    reset: i64,
}

impl Job for SendReset {
    const NAME: &'static str = "customer.send_reset";
    const LIMIT: Duration = Duration::from_secs(60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let messenger = MESSENGER.get(database.services())?;
        let code = password::new_code()?;
        let save = SaveCode {
            reset: self.reset,
            fingerprint: password::fingerprint(&code),
        };
        let Some((to, channel)) = database.execute(&work.caller(), &save).await? else {
            // The customer has a new password meanwhile.
            return Ok(());
        };
        let message = ResetMessage::new(to, channel, code);
        messenger.reset_password(database, &message).await
    }
}

/// Each attempt of the job has a new code, and the one before does not work any more.
struct SaveCode {
    reset: i64,
    fingerprint: Vec<u8>,
}

impl Command for SaveCode {
    const NAME: &'static str = "customer.save_reset_code";
    /// Only the job runs it.
    const ACCESS: Access = Access::Public;
    /// The address and the name of the customer, and the channel.
    type Output = Option<((String, String), i64)>;

    async fn run(&self, tx: &mut Tx) -> Result<Self::Output, CommandError> {
        tx.nothing_to_record();
        store::save_code(tx.db(), self.reset, &self.fingerprint).await
    }
}

/// Not `Debug`, because it has a password.
#[derive(Deserialize)]
pub(crate) struct ChoosePassword {
    code: String,
    password: String,
}

pub(crate) struct SavePassword {
    code: Vec<u8>,
    hash: String,
}

fn wrong_code() -> CommandError {
    let mut problems = Problems::default();
    let message = "This link does not work any more. Ask for a new one";
    problems.add("code", "invalid", message);
    CommandError::Invalid(problems)
}

impl Prepare for ChoosePassword {
    type Command = SavePassword;

    async fn prepare(&self, database: &Database, _: &Caller) -> Result<SavePassword, CommandError> {
        let mut problems = Problems::default();
        password::check_new(&self.password, &mut problems);
        problems.into_result()?;
        let code = password::fingerprint(&self.code);
        // A stranger without a code must not keep the processor busy.
        let known = store::account_of_code(database.read(), &code).await?;
        known.ok_or_else(wrong_code)?;
        let hash = password::PASSWORDS.protect(self.password.clone()).await?;
        Ok(SavePassword { code, hash })
    }
}

impl Command for SavePassword {
    const NAME: &'static str = "customer.reset_password";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        let account = store::account_of_code(tx.db(), &self.code).await?;
        let account = account.ok_or_else(wrong_code)?;
        store::lock(tx.db(), account, None).await?;
        // Another request can have used the code before this one got the lock.
        let still = store::account_of_code(tx.db(), &self.code).await?;
        still.ok_or_else(wrong_code)?;
        store::set_password(tx.db(), account, &self.hash).await?;
        store::delete_resets(tx.db(), account).await?;
        store::end_sessions(tx.db(), account).await?;
        tx.record(ACCOUNT, account, "password_reset");
        start(tx, account, None).await
    }
}
