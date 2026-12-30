//! Codes with which a staff member chooses a password, for an invitation or after the old one was forgotten.

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::email::read_email;
use ecomminux_kernel::job::{Job, Work};
use ecomminux_kernel::secret::{fingerprint, random_text};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::api::{CALLER, MESSENGER, StaffMessage, StaffMessageKind};
use crate::login;
use crate::sign_in::{Device, Done, PASSWORDS, Proof, go_on, problem};
use crate::step::{BEFORE_PASSWORD, NewPassword};

/// Otherwise strangers could fill the mailbox of a staff member.
const MOST_IN_AN_HOUR: i64 = 3;

/// Asks for a message with a code. The answer never says whether somebody has this address.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct AskReset {
    email: String,
}

impl Command for AskReset {
    const NAME: &'static str = "access.ask_reset";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let mut problems = Problems::default();
        let email = read_email(&self.email, &mut problems);
        problems.into_result()?;
        let Some(found) = login::by_email(tx.db(), &email, None).await? else {
            return Ok(());
        };
        if login::lock(tx.db(), found.caller_id, None).await?.is_none() {
            return Ok(());
        }
        let sql = "DELETE FROM access.code WHERE id IN (
                 SELECT id FROM access.code WHERE asked_at < now() - interval '7 days'
                 ORDER BY asked_at LIMIT 10 FOR UPDATE SKIP LOCKED)";
        sqlx::query(sql).execute(tx.db()).await?;
        let sql = "SELECT count(*) FROM access.code WHERE caller_id = $1 AND kind = 'reset'
             AND asked_at > clock_timestamp() - interval '1 hour'";
        let asked: i64 = sqlx::query_scalar(sql)
            .bind(found.caller_id)
            .fetch_one(tx.db())
            .await?;
        if asked < MOST_IN_AN_HOUR {
            send_code(tx, found.caller_id, StaffMessageKind::Reset).await?;
        }
        Ok(())
    }
}

const fn word(kind: StaffMessageKind) -> &'static str {
    match kind {
        StaffMessageKind::Invitation => "invitation",
        StaffMessageKind::Reset => "reset",
    }
}

async fn add_code(
    db: &mut PgConnection,
    staff: i64,
    kind: StaffMessageKind,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO access.code (caller_id, kind) VALUES ($1, $2) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(staff).bind(word(kind));
    Ok(row.fetch_one(db).await?)
}

/// A job makes the code and sends it.
pub(crate) async fn send_code(
    tx: &mut Tx,
    staff: i64,
    kind: StaffMessageKind,
) -> Result<(), CommandError> {
    let code = add_code(tx.db(), staff, kind).await?;
    tx.add_job(&SendCode { code }).await?;
    Ok(())
}

/// For the command line. Gives the code itself.
pub(crate) async fn make_code(tx: &mut Tx, staff: i64) -> Result<String, CommandError> {
    let id = add_code(tx.db(), staff, StaffMessageKind::Reset).await?;
    let code = random_text("")?;
    save_code(tx.db(), id, &fingerprint(&code)).await?;
    Ok(code)
}

/// The code is not in the job, because a job that fails is kept.
#[derive(Serialize, Deserialize)]
pub(crate) struct SendCode {
    code: i64,
}

impl Job for SendCode {
    const NAME: &'static str = "access.send_code";
    const LIMIT: Duration = Duration::from_secs(60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let messenger = MESSENGER.get(database.services())?;
        let text = random_text("")?;
        let save = SaveCode {
            code: self.code,
            fingerprint: fingerprint(&text),
        };
        let Some((kind, to)) = database.execute(&work.caller(), &save).await? else {
            // They have a password or another address meanwhile.
            return Ok(());
        };
        let message = StaffMessage::new(kind, to, text);
        messenger.send(database, &message).await
    }
}

/// Each attempt of the job has a new code, and the one before does not work any more.
struct SaveCode {
    code: i64,
    fingerprint: Vec<u8>,
}

impl Command for SaveCode {
    const NAME: &'static str = "access.save_code";
    /// Only the job runs it.
    const ACCESS: Access = Access::Public;
    /// The address and the name.
    type Output = Option<(StaffMessageKind, (String, String))>;

    async fn run(&self, tx: &mut Tx) -> Result<Self::Output, CommandError> {
        tx.nothing_to_record();
        save_code(tx.db(), self.code, &self.fingerprint).await
    }
}

async fn save_code(
    db: &mut PgConnection,
    code: i64,
    fingerprint: &[u8],
) -> Result<Option<(StaffMessageKind, (String, String))>, CommandError> {
    let sql = "UPDATE access.code o SET fingerprint = $2, expires_at = clock_timestamp()
             + CASE o.kind WHEN 'invitation' THEN interval '3 days' ELSE interval '1 hour' END
         FROM access.caller c JOIN access.login l ON l.caller_id = c.id
         WHERE o.id = $1 AND c.id = o.caller_id AND c.active
         RETURNING o.kind = 'invitation', l.email, c.name";
    let row = sqlx::query_as(sql).bind(code).bind(fingerprint);
    let found: Option<(bool, String, String)> = row.fetch_optional(db).await?;
    Ok(found.map(|(is_invitation, email, name)| {
        let kind = match is_invitation {
            true => StaffMessageKind::Invitation,
            false => StaffMessageKind::Reset,
        };
        (kind, (email, name))
    }))
}

/// Nothing for a code that is unknown, used or too old, and for somebody who is switched off.
async fn staff_of_code(
    db: impl PgExecutor<'_>,
    fingerprint: &[u8],
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT o.caller_id FROM access.code o JOIN access.caller c ON c.id = o.caller_id
         WHERE o.fingerprint = $1 AND o.expires_at > clock_timestamp() AND c.active";
    let row = sqlx::query_scalar(sql).bind(fingerprint);
    Ok(row.fetch_optional(db).await?)
}

// Not `Debug`, because it has a password.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct ChoosePassword {
    code: String,
    password: String,
}

fn wrong_code() -> CommandError {
    let message = "This link does not work any more. Ask for a new one";
    problem("code", "invalid", message)
}

impl Prepare for ChoosePassword {
    type Command = Done;

    async fn prepare(&self, database: &Database, _: &Caller) -> Result<Done, CommandError> {
        let mut problems = Problems::default();
        let valid = (12..=200).contains(&self.password.chars().count());
        problems.check(valid, "password", "invalid", "Enter 12 to 200 characters");
        problems.into_result()?;
        let code = fingerprint(&self.code);
        // A stranger without a code must not keep the processor busy.
        let staff = staff_of_code(database.read(), &code).await?;
        let staff = staff.ok_or_else(wrong_code)?;
        let hash = PASSWORDS.protect(self.password.clone()).await?;
        let save = SavePassword {
            code,
            hash: hash.clone(),
            about: NewPassword::new(staff, self.password.clone()),
        };
        let device = match database.execute(&Caller::staff(staff), &save).await {
            Err(CommandError::UnknownCaller) => return Err(wrong_code()),
            saved => saved?,
        };
        // The steps of other modules count here too. The code shows only who reads the mailbox.
        go_on(database, staff, Proof::Password(hash), Vec::new(), device).await
    }
}

struct SavePassword {
    code: Vec<u8>,
    hash: String,
    about: NewPassword,
}

impl Command for SavePassword {
    const NAME: &'static str = "access.set_password";
    const ACCESS: Access = Access::Public;
    type Output = Device;

    async fn run(&self, tx: &mut Tx) -> Result<Device, CommandError> {
        let staff = self.about.staff;
        login::lock(tx.db(), staff, None)
            .await?
            .ok_or_else(wrong_code)?;
        // Another request can have used the code before this one got the lock.
        if staff_of_code(tx.db(), &self.code).await? != Some(staff) {
            return Err(wrong_code());
        }
        BEFORE_PASSWORD.run(tx, &self.about).await?;
        login::set_password(tx.db(), staff, &self.hash).await?;
        // Before the steps of other modules. Otherwise a stranger who guesses could block the login again before they are done.
        let (id, text) = login::add_device(tx.db(), staff).await?;
        tx.record(CALLER, staff, "password_changed");
        Ok(Device {
            id: Some(id),
            new: Some(text),
        })
    }
}
