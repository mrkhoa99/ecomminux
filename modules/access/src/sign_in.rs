//! Signs staff in and out. The commands run as the staff member as soon as the password was right, so that the audit record has
//! them.

use std::sync::LazyLock;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::password::Passwords;
use serde::{Deserialize, Serialize};

use crate::api::CALLER;
use crate::login;
use crate::step::{BEFORE_SIGN_IN, SigningIn, Steps};

/// Not shared with the customers.
pub(crate) static PASSWORDS: LazyLock<Passwords> = LazyLock::new(Passwords::default);

const LONGEST_EMAIL: usize = 254;
const LONGEST_ANSWER: usize = 10_000;

/// It has a secret, so it cannot be read back, and no endpoint can save it.
#[derive(Clone, Serialize)]
#[serde(untagged)]
pub(crate) enum SignedIn {
    Yes {
        staff: i64,
        session: String,
        expires_at: Time,
    },
    /// A step of another module is needed first.
    NotYet {
        step: &'static str,
        #[serde(rename = "continue")]
        go_on: String,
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

/// The form in which an address is saved and searched.
pub(crate) fn read_email(email: &str, problems: &mut Problems) -> String {
    let email = email.trim().to_lowercase();
    let valid = email.split_once('@').is_some_and(|(person, server)| {
        !person.is_empty()
            && !server.contains('@')
            && server.contains('.')
            && server.split('.').all(|part| !part.is_empty())
    });
    let is_text = !email.contains(|letter: char| {
        letter.is_whitespace() || letter.is_control() || matches!(letter, '<' | '>' | ',' | ';')
    });
    let valid = valid && is_text && email.len() <= LONGEST_EMAIL;
    problems.check(valid, "email", "invalid", "Enter an email address");
    email
}

/// Not `Debug`, because it has a password.
#[derive(Deserialize)]
pub(crate) struct SignIn {
    email: String,
    password: String,
}

impl Prepare for SignIn {
    type Command = Done;

    async fn prepare(&self, database: &Database, caller: &Caller) -> Result<Done, CommandError> {
        // An address with a mistake belongs to nobody, so the answer is the same.
        let email = read_email(&self.email, &mut Problems::default());
        let found = login::by_email(database.read(), &email).await?;
        if found.as_ref().is_some_and(|login| login.blocked) {
            return Err(blocked());
        }
        let hash = found.as_ref().and_then(|login| login.password.clone());
        let fits = PASSWORDS.fits(self.password.clone(), hash).await?;
        let Some(login) = found else {
            // Counts for nobody, so that the answer takes as long as for a known address.
            count(database, caller, 0, wrong()).await?;
            return Err(wrong());
        };
        let (true, Some(password)) = (fits, login.password) else {
            return Err(count(database, caller, login.caller_id, wrong()).await?);
        };
        let proof = Proof::Password(password);
        go_on(database, login.caller_id, proof, Vec::new()).await
    }
}

/// What somebody has shown just now.
pub(crate) enum Proof {
    /// The password that belongs to this hash.
    Password(String),
    /// The right answer to this open step.
    Step(i64),
}

/// Asks for the next step, or signs the staff member in.
pub(crate) async fn go_on(
    database: &Database,
    staff: i64,
    proof: Proof,
    done: Vec<String>,
) -> Result<Done, CommandError> {
    let next = Steps::of(database.hooks())?;
    let next = next.next(database, staff, &done).await?;
    let command = GoOn {
        proof,
        done,
        next,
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
    about: SigningIn,
}

impl Command for GoOn {
    const NAME: &'static str = "access.sign_in";
    const ACCESS: Access = Access::Public;
    type Output = SignedIn;

    async fn run(&self, tx: &mut Tx) -> Result<SignedIn, CommandError> {
        let staff = self.about.staff;
        let login = login::lock(tx.db(), staff).await?.ok_or_else(wrong)?;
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
            let (go_on, end) = login::add_step(tx.db(), staff, step, &self.done).await?;
            return Ok(SignedIn::NotYet {
                step,
                go_on,
                expires_at: Time(end),
            });
        }
        login::forget_failures(tx.db(), staff).await?;
        let (session, end) = login::add_session(tx.db(), staff).await?;
        tx.record(CALLER, staff, "signed_in");
        Ok(SignedIn::Yes {
            staff,
            session,
            expires_at: Time(end),
        })
    }
}

fn too_late() -> CommandError {
    let message = "This took too long. Sign in again";
    problem("continue", "invalid", message)
}

/// Not `Debug`, because it has secrets.
#[derive(Deserialize)]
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
        let wrong = problem("answer", "wrong", "This is not right");
        let wrong = count(database, caller, open.caller_id, wrong).await?;
        if is_blocked(&wrong) || !step.check(database, open.caller_id, &self.answer).await? {
            return Err(wrong);
        }
        open.done.push(open.step);
        go_on(database, open.caller_id, Proof::Step(open.id), open.done).await
    }
}

fn is_blocked(error: &CommandError) -> bool {
    *error == blocked()
}

/// A command of its own, because one that fails saves nothing. Gives `wrong`, or another error if the login is blocked already.
async fn count(
    database: &Database,
    caller: &Caller,
    staff: i64,
    wrong: CommandError,
) -> Result<CommandError, CommandError> {
    let counted = database.execute(caller, &CountWrong { staff }).await?;
    Ok(if counted { wrong } else { blocked() })
}

struct CountWrong {
    staff: i64,
}

impl Command for CountWrong {
    const NAME: &'static str = "access.count_wrong_answer";
    const ACCESS: Access = Access::Public;
    /// False if the login was blocked already.
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        login::count_failure(tx.db(), self.staff).await
    }
}

/// Ends the sign-in of the request. Everybody else has none, so nothing happens.
#[derive(Deserialize)]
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
