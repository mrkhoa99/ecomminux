//! Customers change their own name, password and email address.

use std::time::Duration;

use catalog::api::{ChannelCode, open_market};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use ecomminux_kernel::job::{Job, Work};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{ACCOUNT, ConfirmMessage, MESSENGER, WarnMessage};
use crate::register::check_name;
use crate::sign_in::{CheckedPassword, SignedIn, check_own_password, start};
use crate::{password, store};

/// For each account, and for each new address. Otherwise the shop could be used to fill the mailbox of a stranger.
const MOST_IN_AN_HOUR: i64 = 3;

/// Changes the own name. Orders keep the one that they have.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct ChangeName {
    name: String,
}

impl Command for ChangeName {
    const NAME: &'static str = "customer.change_name";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let customer = tx.caller().customer_id();
        let customer = customer.ok_or(CommandError::UnknownCaller)?;
        let mut problems = Problems::default();
        let name = check_name(&self.name, &mut problems);
        problems.into_result()?;
        store::set_name(tx.db(), customer, &name).await?;
        tx.record(ACCOUNT, customer, "renamed");
        Ok(())
    }
}

// Not `Debug`, because it has passwords.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct ChangePassword {
    /// The one until now.
    password: String,
    new_password: String,
    device: Option<String>,
}

pub(crate) struct SaveNewPassword {
    checked: CheckedPassword,
    hash: String,
}

impl Prepare for ChangePassword {
    type Command = SaveNewPassword;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<SaveNewPassword, CommandError> {
        let mut problems = Problems::default();
        password::check_new("new_password", &self.new_password, &mut problems);
        problems.into_result()?;
        let device = self.device.as_deref();
        let checked = check_own_password(database, caller, &self.password, device).await?;
        let new = self.new_password.clone();
        let hash = password::PASSWORDS.protect(new).await?;
        Ok(SaveNewPassword { checked, hash })
    }
}

impl Command for SaveNewPassword {
    const NAME: &'static str = "customer.change_password";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    /// As after a reset: all sessions and known devices end, and this device gets new ones.
    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        let customer = self.checked.lock(tx).await?;
        store::replace_password(tx.db(), customer, &self.hash).await?;
        tx.record(ACCOUNT, customer, "password_changed");
        start(tx, customer, None).await
    }
}

/// Asks for a link at the new address. The answer never says whether somebody else has it.

// Not `Debug`, because it has a password.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct AskEmailChange {
    email: String,
    password: String,
    device: Option<String>,
    channel: ChannelCode,
}

pub(crate) struct AddEmailChange {
    checked: CheckedPassword,
    email: String,
    channel: ChannelCode,
}

impl Prepare for AskEmailChange {
    type Command = AddEmailChange;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<AddEmailChange, CommandError> {
        let mut problems = Problems::default();
        let email = read_email(&self.email, &mut problems);
        problems.into_result()?;
        let device = self.device.as_deref();
        let checked = check_own_password(database, caller, &self.password, device).await?;
        Ok(AddEmailChange {
            checked,
            email,
            channel: self.channel.clone(),
        })
    }
}

impl Command for AddEmailChange {
    const NAME: &'static str = "customer.ask_email_change";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let open = open_market(tx.db(), &self.channel).await?;
        let customer = self.checked.lock(tx).await?;
        store::delete_old_email_changes(tx.db()).await?;
        let refuse = |code: &'static str, message: &'static str| {
            let mut problems = Problems::default();
            problems.add("email", code, message);
            Err(CommandError::Invalid(problems))
        };
        if self.checked.email == self.email {
            return refuse("same", "Your account has this address already");
        }
        let (own, same) = store::email_changes_of_last_hour(tx.db(), customer, &self.email).await?;
        if own >= MOST_IN_AN_HOUR {
            return refuse("too_often", "You have asked 3 times. Wait an hour");
        }
        let channel = open.channel;
        let change =
            store::add_email_change(tx.db(), customer, channel, &self.email, &self.checked.email);
        let change = change.await?;
        // Other customers have asked for this address. It is not for this one to know.
        if same < MOST_IN_AN_HOUR {
            tx.add_job(&SendEmailLink { change }).await?;
        }
        tx.add_job(&WarnOldEmail { change }).await?;
        tx.nothing_to_record();
        Ok(())
    }
}

/// Makes the code and sends it to the new address. No address is in the job, because a job that fails is kept.
#[derive(Serialize, Deserialize)]
pub(crate) struct SendEmailLink {
    change: i64,
}

impl Job for SendEmailLink {
    const NAME: &'static str = "customer.send_email_link";
    const LIMIT: Duration = Duration::from_secs(60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let messenger = MESSENGER.get(database.services())?;
        let code = password::new_code()?;
        let save = SaveEmailCode {
            change: self.change,
            fingerprint: password::fingerprint(&code),
        };
        let Some((email, channel)) = database.execute(&work.caller(), &save).await? else {
            return Ok(());
        };
        let message = ConfirmMessage {
            email,
            channel,
            code,
        };
        messenger.confirm_email(database, &message).await
    }
}

/// Each attempt of the job has a new code, and the one before does not work any more.
struct SaveEmailCode {
    change: i64,
    fingerprint: Vec<u8>,
}

impl Command for SaveEmailCode {
    const NAME: &'static str = "customer.save_email_code";
    /// Only the job runs it.
    const ACCESS: Access = Access::Public;
    /// The new address and the channel. Nothing if it was replaced meanwhile, or if there is an account with this address.
    type Output = Option<(String, i64)>;

    async fn run(&self, tx: &mut Tx) -> Result<Self::Output, CommandError> {
        tx.nothing_to_record();
        store::save_email_code(tx.db(), self.change, &self.fingerprint).await
    }
}

/// Tells the old address, so that a customer notices a thief before the change counts.
#[derive(Serialize, Deserialize)]
pub(crate) struct WarnOldEmail {
    change: i64,
}

impl Job for WarnOldEmail {
    const NAME: &'static str = "customer.warn_old_email";
    const LIMIT: Duration = Duration::from_secs(60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let messenger = MESSENGER.get(database.services())?;
        // Also if the change has happened already.
        let found = store::old_email(database.read(), self.change).await?;
        // The account was deleted.
        let Some((email, channel)) = found else {
            return Ok(());
        };
        let message = WarnMessage { email, channel };
        messenger.warn_old_email(database, &message).await
    }
}

/// The customer has opened the link. They must be signed in too. Otherwise a stranger who got it after a typing mistake could have
/// their own address in the account, and then choose a new password.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct ConfirmEmail {
    code: String,
}

impl Command for ConfirmEmail {
    const NAME: &'static str = "customer.confirm_email";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let customer = tx.caller().customer_id();
        let customer = customer.ok_or(CommandError::UnknownCaller)?;
        store::lock(tx.db(), customer, None).await?;
        let code = password::fingerprint(&self.code);
        let email = store::email_of_code(tx.db(), customer, &code).await?;
        let mut problems = Problems::default();
        let Some(email) = email else {
            let message = "This link does not work any more, or it is for another account";
            problems.add("code", "invalid", message);
            return Err(CommandError::Invalid(problems));
        };
        if !store::set_email(tx.db(), customer, &email).await? {
            problems.add("email", "taken", "There is an account with this address");
            return Err(CommandError::Invalid(problems));
        }
        store::close_email_changes(tx.db(), customer).await?;
        // They were sent to the old address.
        store::delete_resets(tx.db(), customer).await?;
        tx.record(ACCOUNT, customer, "email_changed");
        Ok(())
    }
}
