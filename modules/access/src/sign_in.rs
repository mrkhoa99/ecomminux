//! Signs staff in and out. The commands run as the staff member as soon as the password was right, so that the audit record has
//! them.

use std::sync::LazyLock;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use ecomminux_kernel::password::Passwords;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::CALLER;
use crate::login::{self, Counted, tell_blocked};
use crate::step::{BEFORE_SIGN_IN, SigningIn, Steps};

/// Not shared with the customers.
pub(crate) static PASSWORDS: LazyLock<Passwords> = LazyLock::new(Passwords::default);

const LONGEST_ANSWER: usize = 10_000;

/// It has a secret, so it cannot be read back, and no endpoint can save it.
#[derive(Clone, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum SignedIn {
    Yes {
        staff: i64,
        session: String,
        /// Only if it is new. The device keeps it for the next sign-in.
        #[serde(skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        expires_at: Time,
    },
    /// A step of another module is needed first.
    NotYet {
        step: &'static str,
        #[serde(rename = "continue")]
        go_on: String,
        /// Only after a new password.
        #[serde(skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        expires_at: Time,
    },
}

/// Gives the answer of something that is done already.
pub(crate) struct Done(SignedIn);

impl Command for Done {
    const NAME: &'static str = "access.answer_sign_in";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        tx.nothing_to_record();
        Ok(self.0.clone())
    }
}

pub(crate) fn problem(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

fn wrong() -> CommandError {
    let message = "The address or the password is wrong";
    problem("password", "wrong", message)
}

pub(crate) fn blocked() -> CommandError {
    let message = "Too many wrong attempts. Wait 15 minutes, or choose a new password";
    problem("password", "blocked", message)
}

// Not `Debug`, because it has a password.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct SignIn {
    email: String,
    password: String,
    /// From an earlier sign-in on this device.
    device: Option<String>,
}

impl Prepare for SignIn {
    type Command = Done;

    async fn prepare(&self, database: &Database, caller: &Caller) -> Result<Done, CommandError> {
        // An address with a mistake belongs to nobody, so the answer is the same.
        let email = read_email(&self.email, &mut Problems::default());
        let found = login::by_email(database.read(), &email, self.device.as_deref()).await?;
        if found.as_ref().is_some_and(|login| login.blocked) {
            database.wrong_password(&email);
            return Err(blocked());
        }
        let hash = found.as_ref().and_then(|login| login.password.clone());
        let fits = PASSWORDS.fits(self.password.clone(), hash).await?;
        let Some(login) = found else {
            // Counts for nobody, so that the answer takes as long as for a known address.
            count(database, caller, 0, None).await?;
            database.wrong_password(&email);
            return Err(wrong());
        };
        let (true, Some(password)) = (fits, login.password) else {
            let (staff, device) = (login.caller_id, login.device);
            let counted = count(database, caller, staff, device).await?;
            database.wrong_password(&email);
            return Err(refuse(staff, device, counted, wrong()));
        };
        let proof = Proof::Password(password);
        let device = Device {
            id: login.device,
            new: None,
        };
        go_on(database, login.caller_id, proof, Vec::new(), device).await
    }
}

/// What somebody has shown just now.
pub(crate) enum Proof {
    /// The password that belongs to this hash.
    Password(String),
    /// The right answer to this open step.
    Step(i64),
}

/// The device that signs in.
#[derive(Default)]
pub(crate) struct Device {
    /// If it is known.
    pub(crate) id: Option<i64>,
    /// The text, if the device does not have it yet.
    pub(crate) new: Option<String>,
}

/// Asks for the next step, or signs the staff member in.
pub(crate) async fn go_on(
    database: &Database,
    staff: i64,
    proof: Proof,
    done: Vec<String>,
    device: Device,
) -> Result<Done, CommandError> {
    let next = Steps::of(database.hooks())?;
    let next = next.next(database, staff, &done).await?;
    let command = GoOn {
        proof,
        done,
        next,
        device,
        about: SigningIn::new(staff, database.sender()),
    };
    match database.execute(&Caller::staff(staff), &command).await {
        // Switched off since the password was checked.
        Err(CommandError::UnknownCaller) => Err(wrong()),
        answer => answer.map(Done),
    }
}

struct GoOn {
    proof: Proof,
    done: Vec<String>,
    next: Option<&'static str>,
    device: Device,
    about: SigningIn,
}

impl Command for GoOn {
    const NAME: &'static str = "access.sign_in";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        let staff = self.about.staff;
        let login = login::lock(tx.db(), staff, self.device.id).await?;
        let login = login.ok_or_else(wrong)?;
        // Everything can have changed since it was checked.
        match &self.proof {
            Proof::Password(_) if login.blocked => return Err(blocked()),
            Proof::Password(hash) if login.password.as_ref() != Some(hash) => return Err(wrong()),
            Proof::Step(id) if !login::use_step(tx.db(), *id).await? => return Err(too_late()),
            _ => {}
        }
        BEFORE_SIGN_IN.run(tx, &self.about).await?;
        if let Some(step) = self.next {
            // The failures stay. Otherwise, whoever knows the password could guess for ever at the step.
            tx.nothing_to_record();
            let (go_on, end) =
                login::add_step(tx.db(), staff, step, &self.done, login.device).await?;
            return Ok(SignedIn::NotYet {
                step,
                go_on,
                device: self.device.new.clone(),
                expires_at: Time(end),
            });
        }
        login::forget_failures(tx.db(), staff, login.device).await?;
        let device = match login.device {
            Some(_) => self.device.new.clone(),
            None => Some(login::add_device(tx.db(), staff).await?.1),
        };
        let (session, end) = login::add_session(tx.db(), staff).await?;
        tx.record(CALLER, staff, "signed_in");
        Ok(SignedIn::Yes {
            staff,
            session,
            device,
            expires_at: Time(end),
        })
    }
}

fn too_late() -> CommandError {
    let message = "This took too long. Sign in again";
    problem("continue", "invalid", message)
}

// Not `Debug`, because it has secrets.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct AnswerStep {
    #[serde(rename = "continue")]
    go_on: String,
    step: String,
    answer: String,
}

impl Prepare for AnswerStep {
    type Command = Done;

    async fn prepare(&self, database: &Database, caller: &Caller) -> Result<Done, CommandError> {
        let open = login::open_step(database.read(), &self.go_on).await?;
        let mut open = open.ok_or_else(too_late)?;
        if open.step != self.step {
            let message = "Another step is open";
            return Err(problem("step", "invalid", message));
        }
        let steps = Steps::of(database.hooks())?;
        let step = steps.find(&open.step).ok_or_else(|| {
            CommandError::internal(format!("the step {:?} has no module any more", open.step))
        })?;
        if self.answer.len() > LONGEST_ANSWER {
            return Err(problem("answer", "invalid", "This is too long"));
        }
        // Counted before the check, so that many answers at once are not free. A finished sign-in forgets them.
        let counted = count(database, caller, open.caller_id, open.device_id).await?;
        let wrong = problem("answer", "wrong", "This is not right");
        if counted == Counted::BlockedBefore
            || !step.check(database, open.caller_id, &self.answer).await?
        {
            return Err(refuse(open.caller_id, open.device_id, counted, wrong));
        }
        open.done.push(open.step);
        let device = Device {
            id: open.device_id,
            new: None,
        };
        let proof = Proof::Step(open.id);
        go_on(database, open.caller_id, proof, open.done, device).await
    }
}

/// The error after a wrong answer: `wrong`, or another one if the login was blocked before.
fn refuse(staff: i64, device: Option<i64>, counted: Counted, wrong: CommandError) -> CommandError {
    match counted {
        Counted::Open => wrong,
        Counted::BlockedNow => {
            tell_blocked(staff, device);
            wrong
        }
        Counted::BlockedBefore => blocked(),
    }
}

/// A command of its own, because one that fails saves nothing.
async fn count(
    database: &Database,
    caller: &Caller,
    staff: i64,
    device: Option<i64>,
) -> Result<Counted, CommandError> {
    let count = CountWrong { staff, device };
    database.execute(caller, &count).await
}

struct CountWrong {
    staff: i64,
    device: Option<i64>,
}

impl Command for CountWrong {
    const NAME: &'static str = "access.count_wrong_answer";
    const ACCESS: Access = Access::Public;
    type Output = Counted;

    async fn run(&self, tx: &mut Tx) -> Result<Counted, CommandError> {
        tx.nothing_to_record();
        do_not_wait_for_disk(tx).await?;
        login::count_failure(tx.db(), self.staff, self.device).await
    }
}

/// Otherwise the answer for a known address takes longer, because only that one has something to save. If the server of the database
/// stops at this moment, some wrong answers of the last second are forgotten.
async fn do_not_wait_for_disk(tx: &mut Tx) -> Result<(), CommandError> {
    let sql = "SET LOCAL synchronous_commit = off";
    sqlx::query(sql).execute(tx.db()).await?;
    Ok(())
}

/// Ends the sign-in of the request. Everybody else has none, so nothing happens.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct SignOut {}

impl Command for SignOut {
    const NAME: &'static str = "access.sign_out";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        if let Some(session) = tx.caller().sign_in_id() {
            login::end_session(tx.db(), session).await?;
        }
        Ok(())
    }
}
