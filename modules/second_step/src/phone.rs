//! Staff set up, change and remove their own phone. A colleague or the operator helps if it is lost.

use std::time::{Duration, SystemTime};

use access::api::{
    MANAGE as MANAGE_ACCESS, count_wrong_answer, email_of, may_act_as, must_not_be_blocked,
    waiting_for,
};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Read, Time};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::STEP;
use crate::code::{new_secret, new_spare, url};
use crate::{settings, store};

const SPARE_CODES: usize = 10;
const FINISH_WITHIN: Duration = Duration::from_secs(10 * 60);

fn problem(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

fn wrong() -> CommandError {
    problem("code", "wrong", "This code is not right, or was used")
}

/// Only somebody who has signed in. Everything else that comes from outside is refused.
fn signed_in(caller: &Caller) -> Result<i64, CommandError> {
    let staff = caller.sign_in_id().and(caller.id());
    staff.ok_or(CommandError::UnknownCaller)
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct State {
    /// Does a phone count?
    active: bool,
    /// How many are left.
    spare_codes: i32,
    /// Does the next sign-in need a code?
    needed: bool,
}

pub(crate) async fn state(read: Read<NoInput>) -> Result<State, CommandError> {
    let staff = signed_in(&read.caller)?;
    let (active, spare_codes) = store::state(read.database.read(), staff).await?;
    Ok(State {
        active,
        spare_codes,
        needed: settings::is_needed(&read.database, staff, active).await?,
    })
}

/// Checks the answer at the sign-in. It is saved also if it is wrong.
pub(crate) struct CheckAnswer {
    pub(crate) staff: i64,
    pub(crate) answer: String,
}

impl Command for CheckAnswer {
    const NAME: &'static str = "second_step.check_answer";
    const ACCESS: Access = Access::Public;
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let phone = store::lock(tx.db(), self.staff).await?;
        if phone.is_active() {
            store::use_code(tx, self.staff, &phone, &self.answer).await
        } else {
            store::finish(tx, self.staff, &phone, &self.answer).await
        }
    }
}

// Not `Debug`, because it has secrets.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct BeginSetup {
    /// During the sign-in, from the answer after the password.
    #[serde(rename = "continue")]
    go_on: Option<String>,
    /// Of the phone that counts now, if there is one.
    code: Option<String>,
}

/// It has secrets, so it cannot be read back, and no endpoint can save it.
#[derive(Clone, Serialize, JsonSchema)]
pub(crate) struct Setup {
    secret: String,
    /// For the picture.
    url: String,
    spare_codes: Vec<String>,
    expires_at: Time,
}

/// Gives the answer of something that is done already.
pub(crate) struct Done<T>(T);

impl<T: Clone + Send + Sync> Command for Done<T> {
    const NAME: &'static str = "second_step.answer";
    const ACCESS: Access = Access::Public;
    type Output = T;

    async fn run(&self, tx: &mut Tx) -> Result<T, CommandError> {
        tx.nothing_to_record();
        Ok(self.0.clone())
    }
}

impl Prepare for BeginSetup {
    type Command = Done<Setup>;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<Done<Setup>, CommandError> {
        let (staff, caller) = match &self.go_on {
            Some(text) => {
                let found = waiting_for(database, text).await?;
                let found = found.filter(|found| found.step == STEP).ok_or_else(|| {
                    problem("continue", "invalid", "This took too long. Sign in again")
                })?;
                (found.staff, Caller::staff(found.staff))
            }
            None => (signed_in(caller)?, caller.clone()),
        };
        let secret = new_secret()?;
        let spares = (0..SPARE_CODES).map(|_| new_spare());
        let save = SaveSetup {
            staff,
            during_sign_in: self.go_on.is_some(),
            code: self.code.clone(),
            secret: secret.clone(),
            spares: spares.collect::<Result<_, _>>()?,
        };
        if !database.execute(&caller, &save).await? {
            return Err(wrong());
        }
        let shop = settings::shop_name(database).await?;
        let email = email_of(database.read(), staff).await?;
        Ok(Done(Setup {
            url: url(&shop, &email.unwrap_or_default(), &secret),
            secret,
            spare_codes: save.spares,
            expires_at: Time(SystemTime::now() + FINISH_WITHIN),
        }))
    }
}

struct SaveSetup {
    staff: i64,
    during_sign_in: bool,
    code: Option<String>,
    secret: String,
    spares: Vec<String>,
}

impl Command for SaveSetup {
    const NAME: &'static str = "second_step.begin_setup";
    const ACCESS: Access = Access::Public;
    /// False for a wrong code. Then the command must be saved, so that it counts.
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let phone = store::lock(tx.db(), self.staff).await?;
        if phone.is_active() {
            // Whoever knows only the password must not get a new phone.
            if self.during_sign_in {
                let text = "there is a phone already, so answer the step with its code";
                return Err(CommandError::Conflict(text));
            }
            let code = self.code.as_deref();
            if !use_own_code(tx, self.staff, &phone, code).await? {
                return Ok(false);
            }
        }
        store::begin(tx, self.staff, &self.secret, &self.spares).await?;
        Ok(true)
    }
}

/// Of somebody who has signed in. A wrong one counts, or a thief at an open laptop could try all of them.
async fn use_own_code(
    tx: &mut Tx,
    staff: i64,
    phone: &store::Phone,
    code: Option<&str>,
) -> Result<bool, CommandError> {
    must_not_be_blocked(tx, staff).await?;
    let Some(code) = code else {
        let message = "Enter a code of the phone that you have now";
        return Err(problem("code", "required", message));
    };
    let is_right = store::use_code(tx, staff, phone, code).await?;
    if !is_right {
        count_wrong_answer(tx, staff).await?;
    }
    Ok(is_right)
}

// Not `Debug`, because it has a code.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct FinishSetup {
    code: String,
}

impl Command for FinishSetup {
    const NAME: &'static str = "second_step.finish_setup";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let staff = signed_in(tx.caller())?;
        let phone = store::lock(tx.db(), staff).await?;
        // Whoever has begun the setup knows the secret, so nobody needs to guess here.
        match store::finish(tx, staff, &phone, &self.code).await? {
            true => Ok(()),
            false => Err(wrong()),
        }
    }
}

// Not `Debug`, because it has a code.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct RemoveOwn {
    code: Option<String>,
}

impl Prepare for RemoveOwn {
    type Command = Done<()>;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<Done<()>, CommandError> {
        let remove = RemoveWithCode {
            staff: signed_in(caller)?,
            code: self.code.clone(),
        };
        match database.execute(caller, &remove).await? {
            true => Ok(Done(())),
            false => Err(wrong()),
        }
    }
}

struct RemoveWithCode {
    staff: i64,
    code: Option<String>,
}

impl Command for RemoveWithCode {
    const NAME: &'static str = "second_step.remove_own_phone";
    const ACCESS: Access = Access::Public;
    /// False for a wrong code.
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let phone = store::lock(tx.db(), self.staff).await?;
        if !phone.is_active() {
            return Err(CommandError::NotFound("phone"));
        }
        let code = self.code.as_deref();
        let is_right = use_own_code(tx, self.staff, &phone, code).await?;
        if is_right {
            store::remove(tx, self.staff).await?;
        }
        Ok(is_right)
    }
}

/// For a colleague who has lost it.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct RemovePhone {
    pub(crate) staff: i64,
}

impl Command for RemovePhone {
    const NAME: &'static str = "second_step.remove_phone";
    const ACCESS: Access = Access::Needs(&MANAGE_ACCESS);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // Without the phone, the password alone is enough again.
        may_act_as(tx, self.staff).await?;
        let phone = store::lock(tx.db(), self.staff).await?;
        if !phone.is_active() {
            return Err(CommandError::NotFound("phone"));
        }
        store::remove(tx, self.staff).await
    }
}

/// So that an old key for encryption is not needed any more.
pub(crate) struct EncryptPhones;

impl Command for EncryptPhones {
    const NAME: &'static str = "second_step.encrypt_phones";
    const ACCESS: Access = Access::Needs(&MANAGE_ACCESS);
    type Output = u32;

    async fn run(&self, tx: &mut Tx) -> Result<u32, CommandError> {
        tx.nothing_to_record();
        store::encrypt_again(tx).await
    }
}
