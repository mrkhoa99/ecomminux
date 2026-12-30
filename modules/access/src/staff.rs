//! Staff with an address, so that they can sign in. The rules are those of [`manage`](crate::manage).
//!
//! Whoever chooses the address of somebody can get a code and act as them. So this counts as giving everything that the staff
//! member already has.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::email::read_email;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::code::{make_code, send_code};
use crate::login;
use crate::manage::{
    AddOwner, AddStaff, CALLER, GiveRole, MANAGE, Manager, check_name, lock_caller,
};
use crate::messenger::StaffMessageKind;
use crate::sign_in::problem;

/// Creates a staff member with these roles, and sends the invitation.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct InviteStaff {
    name: String,
    email: String,
    roles: Option<Vec<i64>>,
}

impl Command for InviteStaff {
    const NAME: &'static str = "access.invite_staff";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
        read_email(&self.email, problems);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let name = self.name.clone();
        let staff = tx.run(&AddStaff { name }).await?;
        let email = read_email(&self.email, &mut Problems::default());
        login::set_email(tx.db(), staff, &email).await?;
        let mut roles = self.roles.clone().unwrap_or_default();
        // Always in the same order, so that two commands do not block each other.
        roles.sort_unstable();
        roles.dedup();
        for role in roles {
            let caller = staff;
            tx.run(&GiveRole { caller, role }).await?;
        }
        send_code(tx, staff, StaffMessageKind::Invitation).await?;
        Ok(staff)
    }
}

/// What is missing stays as it is.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct EditStaff {
    staff: i64,
    name: Option<String>,
    /// Also for a staff member who has none yet.
    email: Option<String>,
}

/// Until the end of the command, nobody else can change the staff member.
pub(crate) async fn lock_staff(tx: &mut Tx, staff: i64) -> Result<(), CommandError> {
    match lock_caller(tx, staff).await {
        Ok(kind) if kind == "staff" => Ok(()),
        Ok(_) | Err(CommandError::NotFound(_)) => Err(CommandError::NotFound("staff member")),
        Err(error) => Err(error),
    }
}

impl Command for EditStaff {
    const NAME: &'static str = "access.edit_staff";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    fn validate(&self, problems: &mut Problems) {
        if let Some(name) = &self.name {
            check_name(problems, name);
        }
        if let Some(email) = &self.email {
            read_email(email, problems);
        }
    }

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        lock_staff(tx, self.staff).await?;
        manager.may_change(tx, self.staff).await?;
        if let Some(name) = &self.name {
            let sql = "UPDATE access.caller SET name = $2 WHERE id = $1";
            let save = sqlx::query(sql).bind(self.staff).bind(name);
            save.execute(tx.db()).await?;
        }
        if let Some(email) = &self.email {
            manager.may_enable(tx, self.staff).await?;
            let email = read_email(email, &mut Problems::default());
            login::set_email(tx.db(), self.staff, &email).await?;
        }
        tx.record(CALLER, self.staff, "edited");
        Ok(())
    }
}

/// Sends the invitation again. The one before does not work any more.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SendInvitation {
    staff: i64,
}

impl Command for SendInvitation {
    const NAME: &'static str = "access.send_invitation";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        lock_staff(tx, self.staff).await?;
        manager.may_enable(tx, self.staff).await?;
        let login = lock_login(tx, self.staff).await?;
        if login.password.is_some() {
            let text = "the staff member has a password, and can ask for a new one when signing in";
            return Err(CommandError::Conflict(text));
        }
        login::end_all(tx.db(), self.staff).await?;
        send_code(tx, self.staff, StaffMessageKind::Invitation).await?;
        tx.record(CALLER, self.staff, "invited");
        Ok(())
    }
}

async fn lock_login(tx: &mut Tx, staff: i64) -> Result<login::Login, CommandError> {
    if let Some(login) = login::lock(tx.db(), staff, None).await? {
        return Ok(login);
    }
    let sql = "SELECT active FROM access.caller WHERE id = $1";
    let active: bool = sqlx::query_scalar(sql)
        .bind(staff)
        .fetch_one(tx.db())
        .await?;
    if active {
        let message = "This staff member has no address yet";
        return Err(problem("email", "required", message));
    }
    Err(CommandError::Conflict("the staff member is switched off"))
}

/// For the command line.
pub(crate) struct AddOwnerWithCode {
    pub(crate) name: String,
    pub(crate) email: String,
}

impl Command for AddOwnerWithCode {
    const NAME: &'static str = "access.add_owner_with_code";
    const ACCESS: Access = Access::Needs(&MANAGE);
    /// The ID and the code.
    type Output = (i64, String);

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
        read_email(&self.email, problems);
    }

    async fn run(&self, tx: &mut Tx) -> Result<(i64, String), CommandError> {
        let name = self.name.clone();
        let staff = tx.run(&AddOwner { name }).await?;
        let email = read_email(&self.email, &mut Problems::default());
        login::set_email(tx.db(), staff, &email).await?;
        Ok((staff, make_code(tx, staff).await?))
    }
}

/// For the command line, if emails do not work or nobody else can help.
pub(crate) struct MakeCode {
    /// Without it, the address says who it is.
    pub(crate) staff: Option<i64>,
    pub(crate) email: Option<String>,
}

impl Command for MakeCode {
    const NAME: &'static str = "access.make_code";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = String;

    fn validate(&self, problems: &mut Problems) {
        if let Some(email) = &self.email {
            read_email(email, problems);
        }
        let known = self.staff.is_some() || self.email.is_some();
        problems.check(known, "staff", "required", "Enter the ID or the address");
    }

    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        let manager = Manager::of(tx)?;
        let email = self.email.as_ref();
        let email = email.map(|email| read_email(email, &mut Problems::default()));
        let staff = match (self.staff, &email) {
            (Some(staff), _) => staff,
            (None, Some(email)) => {
                let sql = "SELECT caller_id FROM access.login WHERE email = $1";
                let row = sqlx::query_scalar(sql).bind(email);
                let found: Option<i64> = row.fetch_optional(tx.db()).await?;
                found.ok_or(CommandError::NotFound("staff member"))?
            }
            (None, None) => return Err(CommandError::NotFound("staff member")),
        };
        lock_staff(tx, staff).await?;
        manager.may_enable(tx, staff).await?;
        if let (Some(_), Some(email)) = (self.staff, &email) {
            login::set_email(tx.db(), staff, email).await?;
        }
        lock_login(tx, staff).await?;
        tx.record(CALLER, staff, "code_made");
        make_code(tx, staff).await
    }
}
