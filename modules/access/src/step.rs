//! What other modules can add to the sign-in of staff. They can only make it harder.

use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;

use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::hook::{AdjustPlace, CheckPlace, Hook, Hooks};

/// A step after the password, such as a code from a phone. An error always means that nobody gets in.
///
/// It runs outside of a transaction, so it may ask another company. It has 30 seconds.
pub trait SignInStep: Send + Sync {
    /// In small letters, such as `phone_code`. The website of the staff knows from it what to ask.
    fn name(&self) -> &'static str;

    /// Does this staff member need the step now? It can also send a message, because it is asked once for each sign-in.
    fn is_needed<'a>(&'a self, database: &'a Database, staff: i64) -> Answering<'a, bool>;

    /// Is this the right answer? The platform counts each one, and allows 10 in 15 minutes. If an answer must work only once,
    /// the step has to remember it.
    fn check<'a>(
        &'a self,
        database: &'a Database,
        staff: i64,
        answer: &'a str,
    ) -> Answering<'a, bool>;
}

/// All steps of the project, in the order of the modules.
/// Only [`add_step`] can change it, so that no module can take away the step of another one.
#[derive(Clone)]
pub struct Steps(Vec<Arc<dyn SignInStep>>);

/// See [`add_step`].
pub const SIGN_IN_STEPS: AdjustPlace<(), Steps> = AdjustPlace::new(
    "access.sign_in_steps",
    "Steps after the password of a staff member",
    |(), steps| steps.0.iter().all(|step| is_name(step.name())),
);

/// Runs after the right password and after each step. Refuse here to keep somebody out.
pub const BEFORE_SIGN_IN: CheckPlace<SigningIn> = CheckPlace::new(
    "access.before_sign_in",
    "Before a staff member is signed in",
);

/// Runs before a new password of a staff member is saved. It is in the transaction, so it must be fast.
pub const BEFORE_PASSWORD: CheckPlace<NewPassword> = CheckPlace::new(
    "access.before_password",
    "Before a new password of a staff member is saved",
);

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct SigningIn {
    pub staff: i64,
    /// The network address of the request. An IPv6 address has only its first half. It is `None` if the server does not know
    /// it, and a rule about addresses must refuse then.
    pub sender: Option<IpAddr>,
}

impl SigningIn {
    pub(crate) const fn new(staff: i64, sender: Option<IpAddr>) -> Self {
        Self { staff, sender }
    }
}

/// The password is as it was typed. Never save it, and never write it to a log.
#[non_exhaustive]
pub struct NewPassword {
    pub staff: i64,
    pub password: String,
}

impl NewPassword {
    pub(crate) const fn new(staff: i64, password: String) -> Self {
        Self { staff, password }
    }
}

impl fmt::Debug for NewPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NewPassword(hidden)")
    }
}

/// Adds a step to the sign-in of staff. Put the result in the list of [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn add_step(step: Arc<dyn SignInStep>) -> Hook {
    Hook::adjust(&SIGN_IN_STEPS, move |(), all: Steps| {
        all.add(Arc::clone(&step))
    })
}

fn is_name(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    !name.is_empty() && name.chars().all(fits)
}

impl Steps {
    pub(crate) fn of(hooks: &Hooks) -> Result<Self, CommandError> {
        SIGN_IN_STEPS.run(hooks, &(), Self(Vec::new()))
    }

    fn add(mut self, step: Arc<dyn SignInStep>) -> Result<Self, CommandError> {
        if self.find(step.name()).is_some() {
            let text = format!("the step {:?} of the sign-in exists already", step.name());
            return Err(CommandError::internal(text));
        }
        self.0.push(step);
        Ok(self)
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Arc<dyn SignInStep>> {
        self.0.iter().find(|step| step.name() == name)
    }

    /// The first one that this staff member still needs.
    pub(crate) async fn next(
        &self,
        database: &Database,
        staff: i64,
        done: &[String],
    ) -> Result<Option<&'static str>, CommandError> {
        for step in &self.0 {
            let is_done = done.iter().any(|name| name == step.name());
            if !is_done && step.is_needed(database, staff).await? {
                return Ok(Some(step.name()));
            }
        }
        Ok(None)
    }
}
