use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::guest::move_all;
use crate::{password, session, store};

/// The answer to a customer who is signed in now. It has a secret, so it cannot be read back, and no endpoint can save it.
#[derive(Serialize, JsonSchema)]
pub(crate) struct SignedIn {
    customer: i64,
    session: String,
    /// Only if it is new. The device keeps it for the next sign-in.
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    expires_at: Time,
}

/// Signs a customer in, and moves what they had as a guest. A device that is not known is remembered. The command must hold the lock of the account.
pub(crate) async fn start(
    tx: &mut Tx,
    customer: i64,
    device: Option<i64>,
) -> Result<SignedIn, CommandError> {
    move_all(tx, customer).await?;
    let device = match device {
        Some(_) => None,
        None => Some(store::add_device(tx.db(), customer).await?.1),
    };
    let (session, expires_at) = session::open(tx, customer).await?;
    Ok(SignedIn {
        customer,
        session,
        device,
        expires_at: Time(expires_at),
    })
}

// Not `Debug`, because it has a password.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct SignIn {
    email: String,
    password: String,
    /// From an earlier sign-in on this device.
    device: Option<String>,
}

/// Somebody has entered the password that belongs to this hash.
pub(crate) struct StartSession {
    account: i64,
    device: Option<i64>,
    hash: String,
}

struct CountWrong {
    account: i64,
    device: Option<i64>,
}

fn wrong() -> CommandError {
    let mut problems = Problems::default();
    let message = "The address or the password is wrong";
    problems.add("password", "wrong", message);
    CommandError::Invalid(problems)
}

fn blocked() -> CommandError {
    let mut problems = Problems::default();
    let message = "Too many wrong passwords. Wait 15 minutes, or choose a new password";
    problems.add("password", "blocked", message);
    CommandError::Invalid(problems)
}

impl Prepare for SignIn {
    type Command = StartSession;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<StartSession, CommandError> {
        // An address with a mistake has no account, so the answer is the same.
        let email = read_email(&self.email, &mut Problems::default());
        let found = store::by_email(database.read(), &email, self.device.as_deref()).await?;
        if found.as_ref().is_some_and(|account| account.blocked) {
            database.wrong_password(&email);
            return Err(blocked());
        }
        let hash = found.as_ref().map(|account| account.password.clone());
        let fits = password::PASSWORDS
            .fits(self.password.clone(), hash)
            .await?;
        if !fits {
            database.wrong_password(&email);
        }
        let Some(account) = found else {
            // Counts for nobody, so that the answer takes as long as for a known address.
            let count = CountWrong {
                account: 0,
                device: None,
            };
            database.execute(caller, &count).await?;
            return Err(wrong());
        };
        if !fits {
            // A command of its own, because one that fails saves nothing.
            let count = CountWrong {
                account: account.id,
                device: account.device,
            };
            return Err(match database.execute(caller, &count).await? {
                true => wrong(),
                false => blocked(),
            });
        }
        Ok(StartSession {
            account: account.id,
            device: account.device,
            hash: account.password,
        })
    }
}

impl Command for CountWrong {
    const NAME: &'static str = "customer.count_wrong_password";
    const ACCESS: Access = Access::Public;
    /// False if the account was blocked already.
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        // Otherwise the answer for a known address takes longer, because only that one has something to save. If the server of the
        // database stops at this moment, some wrong passwords of the last second are forgotten.
        let sql = "SET LOCAL synchronous_commit = off";
        sqlx::query(sql).execute(tx.db()).await?;
        store::count_failure(tx.db(), self.account, self.device).await
    }
}

impl Command for StartSession {
    const NAME: &'static str = "customer.sign_in";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        tx.nothing_to_record();
        let account = store::lock(tx.db(), self.account, self.device).await?;
        // Both can have changed while the password was checked.
        if account.blocked {
            return Err(blocked());
        }
        if account.password != self.hash {
            return Err(wrong());
        }
        store::forget_failures(tx.db(), self.account, account.device).await?;
        start(tx, self.account, account.device).await
    }
}

/// A customer who is signed in has entered their password again.
pub(crate) struct CheckedPassword {
    customer: i64,
    /// The address at that moment.
    pub(crate) email: String,
    hash: String,
}

/// For a change that a stolen session alone must not make. It is the same check as for signing in, so wrong passwords count in the
/// same way.
pub(crate) async fn check_own_password(
    database: &Database,
    caller: &Caller,
    password: &str,
    device: Option<&str>,
) -> Result<CheckedPassword, CommandError> {
    let customer = caller.customer_id().ok_or(CommandError::UnknownCaller)?;
    let account = store::account(database.read(), customer).await?;
    let (_, email, _) = account.ok_or(CommandError::UnknownCaller)?;
    let sign_in = SignIn {
        email: email.clone(),
        password: password.to_owned(),
        device: device.map(str::to_owned),
    };
    let hash = sign_in.prepare(database, caller).await?.hash;
    Ok(CheckedPassword {
        customer,
        email,
        hash,
    })
}

impl CheckedPassword {
    /// Locks the account, and gives the customer. Somebody can have chosen a new password or address while this one was checked.
    pub(crate) async fn lock(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        if tx.caller().customer_id() != Some(self.customer) {
            return Err(CommandError::UnknownCaller);
        }
        let account = store::lock(tx.db(), self.customer, None).await?;
        let now = store::account(tx.db(), self.customer).await?;
        let has_email = now.is_some_and(|(_, email, _)| email == self.email);
        if account.password != self.hash || !has_email {
            return Err(wrong());
        }
        Ok(self.customer)
    }

    pub(crate) fn customer(&self) -> i64 {
        self.customer
    }
}

/// Ends the session of the request. A guest has none, so nothing happens.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct SignOut {}

impl Command for SignOut {
    const NAME: &'static str = "customer.sign_out";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        if let Some(session) = tx.caller().session_id() {
            store::end_session(tx.db(), session).await?;
        }
        Ok(())
    }
}
