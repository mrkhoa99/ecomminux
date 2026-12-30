//! The commands that manage access. Two rules keep it safe:
//!
//! 1. Nobody can give a permission that they do not have. A key, switching on and renewing count as
//!    giving everything that the target already has.
//! 2. Only an owner can change an owner, and the last active owner stays.
//!
//! Commands lock a role before a caller, so they never wait for each other in a circle.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::key::{AccessKey, START};
use crate::login;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use ecomminux_kernel::secret::{fingerprint, random_text};

/// Create staff, apps, agents, roles and access keys.
pub const MANAGE: Permission = Permission::new(
    "access.manage",
    "Manage staff, apps, agents and their access",
);

const MAX_NAME_LENGTH: usize = 100;
const MAX_DAYS: u16 = 365;
const MAX_KEYS: i64 = 2;

pub(crate) const CALLER: &str = "access.caller";
const ROLE: &str = "access.role";

/// Who runs the command.
#[derive(Clone, Copy)]
pub(crate) enum Manager {
    /// May do everything.
    System,
    Saved(i64),
}

impl Manager {
    /// Refuses agents. An agent could otherwise create an app, which has no expiry date and no staff
    /// member behind it.
    pub(crate) fn of(tx: &Tx) -> Result<Self, CommandError> {
        let caller = tx.caller();
        if caller.is_system() {
            return Ok(Self::System);
        }
        match caller.id() {
            Some(id) if !caller.is_agent() => Ok(Self::Saved(id)),
            _ => Err(CommandError::NotAllowed(MANAGE.name().to_owned())),
        }
    }

    async fn must_be_owner(self, tx: &mut Tx) -> Result<(), CommandError> {
        match self {
            Self::Saved(id) if !is_owner(tx, id).await? => {
                Err(CommandError::NotAllowed("owner".to_owned()))
            }
            _ => Ok(()),
        }
    }

    /// Rule 1.
    async fn must_have(self, tx: &mut Tx, permissions: &[String]) -> Result<(), CommandError> {
        let Self::Saved(id) = self else {
            return Ok(());
        };
        let missing: Option<String> = sqlx::query_scalar(
            "SELECT given.permission FROM unnest($2::text[]) AS given (permission)
             WHERE NOT EXISTS (
                 SELECT FROM access.caller_role g JOIN access.role r ON r.id = g.role_id
                 WHERE g.caller_id = $1 AND (r.owner OR EXISTS (
                     SELECT FROM access.role_permission p
                     WHERE p.role_id = r.id AND p.permission = given.permission)))
             ORDER BY given.permission LIMIT 1",
        )
        .bind(id)
        .bind(permissions)
        .fetch_optional(tx.db())
        .await?;
        missing.map_or(Ok(()), |name| Err(CommandError::NotAllowed(name)))
    }

    /// Rule 2. The target must be locked, so that it cannot become an owner meanwhile.
    pub(crate) async fn may_change(self, tx: &mut Tx, target: i64) -> Result<(), CommandError> {
        if is_owner(tx, target).await? {
            self.must_be_owner(tx).await?;
        }
        Ok(())
    }

    /// Both rules, for a command that lets the target use what it already has.
    pub(crate) async fn may_enable(self, tx: &mut Tx, target: i64) -> Result<(), CommandError> {
        self.may_change(tx, target).await?;
        let has: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT p.permission
             FROM access.caller_role g JOIN access.role_permission p USING (role_id)
             WHERE g.caller_id = $1",
        )
        .bind(target)
        .fetch_all(tx.db())
        .await?;
        self.must_have(tx, &has).await
    }
}

async fn is_owner(tx: &mut Tx, caller: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM access.caller_role g JOIN access.role r ON r.id = g.role_id
             WHERE g.caller_id = $1 AND r.owner)",
    )
    .bind(caller)
    .fetch_one(tx.db())
    .await
}

/// Locks a caller, and returns its kind.
pub(crate) async fn lock_caller(tx: &mut Tx, id: i64) -> Result<String, CommandError> {
    sqlx::query_scalar("SELECT kind FROM access.caller WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(tx.db())
        .await?
        .ok_or(CommandError::NotFound("caller"))
}

/// Every command that can remove an owner takes this lock first. Without it, two owners could remove
/// each other at the same moment.
async fn lock_owner_role(tx: &mut Tx) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT FROM access.role WHERE owner FOR UPDATE")
        .execute(tx.db())
        .await?;
    Ok(())
}

/// Needs the lock on the owner role.
async fn another_owner_must_stay(tx: &mut Tx, target: i64) -> Result<(), CommandError> {
    let is_last: bool = sqlx::query_scalar(
        "SELECT coalesce(bool_and(c.id = $1), false)
         FROM access.caller c
         JOIN access.caller_role g ON g.caller_id = c.id
         JOIN access.role r ON r.id = g.role_id
         WHERE r.owner AND c.active",
    )
    .bind(target)
    .fetch_one(tx.db())
    .await?;
    if is_last {
        return Err(CommandError::Conflict("the last active owner must stay"));
    }
    Ok(())
}

pub(crate) fn check_name(problems: &mut Problems, name: &str) {
    let valid = !name.trim().is_empty()
        && name.chars().count() <= MAX_NAME_LENGTH
        && !name.contains(char::is_control);
    let message = "Enter 1 to 100 characters, without control characters";
    problems.check(valid, "name", "invalid", message);
}

fn check_days(problems: &mut Problems, days: u16) {
    let valid = (1..=MAX_DAYS).contains(&days);
    problems.check(valid, "days", "out_of_range", "Enter 1 to 365 days");
}

/// Creates a staff member without any role.
#[derive(Clone, Debug, Serialize)]
pub struct AddStaff {
    pub name: String,
}

impl Command for AddStaff {
    const NAME: &'static str = "access.add_staff";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        add_caller(tx, "staff", &self.name).await
    }
}

/// Creates an app without any role or key.
#[derive(Clone, Debug, Serialize)]
pub struct AddApp {
    pub name: String,
}

impl Command for AddApp {
    const NAME: &'static str = "access.add_app";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        add_caller(tx, "app", &self.name).await
    }
}

async fn add_caller(tx: &mut Tx, kind: &'static str, name: &str) -> Result<i64, CommandError> {
    Manager::of(tx)?;
    let id =
        sqlx::query_scalar("INSERT INTO access.caller (kind, name) VALUES ($1, $2) RETURNING id")
            .bind(kind)
            .bind(name)
            .fetch_one(tx.db())
            .await?;
    tx.record(CALLER, id, "created");
    Ok(id)
}

/// Creates an agent without any role or key.
#[derive(Clone, Debug, Serialize)]
pub struct AddAgent {
    pub name: String,
    /// The staff member. The agent is never allowed more than this person.
    pub works_for: i64,
    /// How long the agent works, 1 to 365 days.
    pub days: u16,
}

impl Command for AddAgent {
    const NAME: &'static str = "access.add_agent";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
        check_days(problems, self.days);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        Manager::of(tx)?;
        let id: Option<i64> = sqlx::query_scalar(
            "INSERT INTO access.caller (kind, name, works_for, expires_at)
             SELECT 'agent', $1, id, statement_timestamp() + make_interval(days => $3)
             FROM access.caller WHERE id = $2 AND kind = 'staff'
             RETURNING id",
        )
        .bind(&self.name)
        .bind(self.works_for)
        .bind(i32::from(self.days))
        .fetch_optional(tx.db())
        .await?;
        let id = id.ok_or(CommandError::NotFound("staff member"))?;
        tx.record(CALLER, id, "created");
        Ok(id)
    }
}

/// Creates a staff member who is an owner.
#[derive(Clone, Debug, Serialize)]
pub struct AddOwner {
    pub name: String,
}

impl Command for AddOwner {
    const NAME: &'static str = "access.add_owner";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let role = sqlx::query_scalar("SELECT id FROM access.role WHERE owner")
            .fetch_one(tx.db())
            .await?;
        let name = self.name.clone();
        let caller = tx.run(&AddStaff { name }).await?;
        tx.run(&GiveRole { caller, role }).await?;
        Ok(caller)
    }
}

/// Stops a staff member, app or agent. The agents of a staff member stop too, and the staff member is signed out everywhere.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SwitchOff {
    pub caller: i64,
}

impl Command for SwitchOff {
    const NAME: &'static str = "access.switch_off";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        lock_owner_role(tx).await?;
        lock_caller(tx, self.caller).await?;
        manager.may_change(tx, self.caller).await?;
        another_owner_must_stay(tx, self.caller).await?;
        sqlx::query("UPDATE access.caller SET active = false WHERE id = $1")
            .bind(self.caller)
            .execute(tx.db())
            .await?;
        // Switching on again must not bring them back.
        login::end_all(tx.db(), self.caller).await?;
        tx.record(CALLER, self.caller, "switched_off");
        Ok(())
    }
}

/// Lets a caller work again, with the roles and keys that it had.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SwitchOn {
    pub caller: i64,
}

impl Command for SwitchOn {
    const NAME: &'static str = "access.switch_on";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        lock_caller(tx, self.caller).await?;
        manager.may_enable(tx, self.caller).await?;
        sqlx::query("UPDATE access.caller SET active = true WHERE id = $1")
            .bind(self.caller)
            .execute(tx.db())
            .await?;
        tx.record(CALLER, self.caller, "switched_on");
        Ok(())
    }
}

/// Gives an agent a new expiry date, counted from now.
#[derive(Clone, Debug, Serialize)]
pub struct RenewAgent {
    pub agent: i64,
    /// 1 to 365 days.
    pub days: u16,
}

impl Command for RenewAgent {
    const NAME: &'static str = "access.renew_agent";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    fn validate(&self, problems: &mut Problems) {
        check_days(problems, self.days);
    }

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        if lock_caller(tx, self.agent).await? != "agent" {
            return Err(CommandError::NotFound("agent"));
        }
        manager.may_enable(tx, self.agent).await?;
        sqlx::query(
            "UPDATE access.caller
             SET expires_at = statement_timestamp() + make_interval(days => $2) WHERE id = $1",
        )
        .bind(self.agent)
        .bind(i32::from(self.days))
        .execute(tx.db())
        .await?;
        tx.record(CALLER, self.agent, "edited");
        Ok(())
    }
}

/// Creates a named group of permissions.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddRole {
    pub name: String,
    /// Names of permissions, such as `catalog.edit`.
    pub permissions: Vec<String>,
}

impl Command for AddRole {
    const NAME: &'static str = "access.add_role";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let manager = Manager::of(tx)?;
        must_be_declared(tx, &self.permissions, &[]).await?;
        manager.must_have(tx, &self.permissions).await?;
        let id = sqlx::query_scalar("INSERT INTO access.role (name) VALUES ($1) RETURNING id")
            .bind(&self.name)
            .fetch_one(tx.db())
            .await
            .map_err(name_is_taken)?;
        save_permissions(tx, id, &self.permissions).await?;
        tx.record(ROLE, id, "created");
        Ok(id)
    }
}

/// Changes the name and the permissions of a role, for everyone who has it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditRole {
    pub role: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
    /// All permissions of the role. Those that are not in this list are taken away.
    pub permissions: Vec<String>,
}

impl Command for EditRole {
    const NAME: &'static str = "access.edit_role";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = Version;

    fn validate(&self, problems: &mut Problems) {
        check_name(problems, &self.name);
    }

    async fn run(&self, tx: &mut Tx) -> Result<Version, CommandError> {
        let manager = Manager::of(tx)?;
        let next = self.version.check(lock_normal_role(tx, self.role).await?)?;
        let before = permissions_of_role(tx, self.role).await?;
        // A permission of a removed module may stay.
        must_be_declared(tx, &self.permissions, &before).await?;
        let mut added = self.permissions.clone();
        added.retain(|name| !before.contains(name));
        manager.must_have(tx, &added).await?;
        sqlx::query("UPDATE access.role SET name = $2, version = $3 WHERE id = $1")
            .bind(self.role)
            .bind(&self.name)
            .bind(next)
            .execute(tx.db())
            .await
            .map_err(name_is_taken)?;
        sqlx::query("DELETE FROM access.role_permission WHERE role_id = $1")
            .bind(self.role)
            .execute(tx.db())
            .await?;
        save_permissions(tx, self.role, &self.permissions).await?;
        tx.record(ROLE, self.role, "edited");
        Ok(next)
    }
}

/// Removes a role, and takes it away from everyone who has it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemoveRole {
    pub role: i64,
}

impl Command for RemoveRole {
    const NAME: &'static str = "access.remove_role";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        Manager::of(tx)?;
        lock_normal_role(tx, self.role).await?;
        sqlx::query("DELETE FROM access.role WHERE id = $1")
            .bind(self.role)
            .execute(tx.db())
            .await?;
        tx.record(ROLE, self.role, "removed");
        Ok(())
    }
}

/// Locks a role that is not the owner role, and returns its version.
async fn lock_normal_role(tx: &mut Tx, id: i64) -> Result<Version, CommandError> {
    let role: Option<(Version, bool)> =
        sqlx::query_as("SELECT version, owner FROM access.role WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(tx.db())
            .await?;
    match role {
        None => Err(CommandError::NotFound("role")),
        Some((_, true)) => Err(CommandError::Conflict("the owner role cannot be changed")),
        Some((version, false)) => Ok(version),
    }
}

async fn permissions_of_role(tx: &mut Tx, role: i64) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT permission FROM access.role_permission WHERE role_id = $1")
        .bind(role)
        .fetch_all(tx.db())
        .await
}

/// A typing mistake in a permission would otherwise look saved and allow nothing.
async fn must_be_declared(
    tx: &mut Tx,
    permissions: &[String],
    known: &[String],
) -> Result<(), CommandError> {
    let declared = tx.declared_permissions(permissions).await?;
    let mut problems = Problems::default();
    for (index, name) in permissions.iter().enumerate() {
        if !declared.contains(name) && !known.contains(name) {
            let field = format!("permissions[{index}]");
            problems.add(field, "unknown", "Choose a permission that exists");
        }
    }
    if problems.iter().next().is_some() {
        return Err(CommandError::Invalid(problems));
    }
    Ok(())
}

async fn save_permissions(
    tx: &mut Tx,
    role: i64,
    permissions: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO access.role_permission (role_id, permission)
         SELECT DISTINCT $1::bigint, name FROM unnest($2::text[]) name",
    )
    .bind(role)
    .bind(permissions)
    .execute(tx.db())
    .await?;
    Ok(())
}

fn name_is_taken(error: sqlx::Error) -> CommandError {
    let constraint = error.as_database_error().and_then(|e| e.constraint());
    if constraint == Some("role_name") {
        CommandError::Conflict("another role has this name")
    } else {
        error.into()
    }
}

/// Gives a caller one more role.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct GiveRole {
    pub caller: i64,
    pub role: i64,
}

impl Command for GiveRole {
    const NAME: &'static str = "access.give_role";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        // The role cannot be edited or removed until this is saved.
        let owner: bool =
            sqlx::query_scalar("SELECT owner FROM access.role WHERE id = $1 FOR SHARE")
                .bind(self.role)
                .fetch_optional(tx.db())
                .await?
                .ok_or(CommandError::NotFound("role"))?;
        let kind = lock_caller(tx, self.caller).await?;
        manager.may_change(tx, self.caller).await?;
        if owner {
            manager.must_be_owner(tx).await?;
            if kind != "staff" {
                return Err(CommandError::Conflict("only staff can be owners"));
            }
        }
        let gets = permissions_of_role(tx, self.role).await?;
        manager.must_have(tx, &gets).await?;
        let given = sqlx::query(
            "INSERT INTO access.caller_role (caller_id, role_id) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
        )
        .bind(self.caller)
        .bind(self.role)
        .execute(tx.db())
        .await?;
        record_if_changed(tx, self.caller, given.rows_affected());
        Ok(())
    }
}

/// Takes a role away from a caller.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TakeRole {
    pub caller: i64,
    pub role: i64,
}

impl Command for TakeRole {
    const NAME: &'static str = "access.take_role";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let manager = Manager::of(tx)?;
        let owner: bool = sqlx::query_scalar("SELECT owner FROM access.role WHERE id = $1")
            .bind(self.role)
            .fetch_optional(tx.db())
            .await?
            .ok_or(CommandError::NotFound("role"))?;
        if owner {
            lock_owner_role(tx).await?;
        }
        lock_caller(tx, self.caller).await?;
        manager.may_change(tx, self.caller).await?;
        if owner {
            another_owner_must_stay(tx, self.caller).await?;
        }
        let taken =
            sqlx::query("DELETE FROM access.caller_role WHERE caller_id = $1 AND role_id = $2")
                .bind(self.caller)
                .bind(self.role)
                .execute(tx.db())
                .await?;
        record_if_changed(tx, self.caller, taken.rows_affected());
        Ok(())
    }
}

fn record_if_changed(tx: &mut Tx, caller: i64, rows: u64) {
    if rows > 0 {
        tx.record(CALLER, caller, "edited");
    } else {
        tx.nothing_to_record();
    }
}

/// Creates an access key for an app or agent. It can have two usable keys, so that one can be replaced
/// without a break.
#[derive(Clone, Debug, Serialize)]
pub struct CreateKey {
    pub caller: i64,
    /// How long the key works, 1 to 365 days. `None` means until it is cancelled.
    pub days: Option<u16>,
}

impl Command for CreateKey {
    const NAME: &'static str = "access.create_key";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = AccessKey;

    fn validate(&self, problems: &mut Problems) {
        if let Some(days) = self.days {
            check_days(problems, days);
        }
    }

    async fn run(&self, tx: &mut Tx) -> Result<AccessKey, CommandError> {
        let manager = Manager::of(tx)?;
        if lock_caller(tx, self.caller).await? == "staff" {
            return Err(CommandError::Conflict("staff do not use access keys"));
        }
        // Whoever has the key can act as this caller.
        manager.may_enable(tx, self.caller).await?;
        let usable: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM access.access_key
             WHERE caller_id = $1 AND cancelled_at IS NULL
                 AND (expires_at IS NULL OR expires_at > statement_timestamp())",
        )
        .bind(self.caller)
        .fetch_one(tx.db())
        .await?;
        if usable >= MAX_KEYS {
            return Err(CommandError::Conflict("the caller already has two keys"));
        }
        let text = random_text(START)?;
        let id = sqlx::query_scalar(
            "INSERT INTO access.access_key (caller_id, fingerprint, expires_at)
             VALUES ($1, $2, statement_timestamp() + make_interval(days => $3)) RETURNING id",
        )
        .bind(self.caller)
        .bind(fingerprint(&text))
        .bind(self.days.map(i32::from))
        .fetch_one(tx.db())
        .await?;
        tx.record(CALLER, self.caller, "edited");
        Ok(AccessKey::new(id, text))
    }
}

/// Stops an access key for ever.
#[derive(Clone, Debug, Serialize)]
pub struct CancelKey {
    /// The ID of the key, not its secret text.
    pub key: i64,
}

impl Command for CancelKey {
    const NAME: &'static str = "access.cancel_key";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        Manager::of(tx)?;
        let caller = sqlx::query_scalar("SELECT caller_id FROM access.access_key WHERE id = $1")
            .bind(self.key)
            .fetch_optional(tx.db())
            .await?
            .ok_or(CommandError::NotFound("access key"))?;
        lock_caller(tx, caller).await?;
        let cancelled = sqlx::query(
            "UPDATE access.access_key SET cancelled_at = clock_timestamp()
             WHERE id = $1 AND cancelled_at IS NULL",
        )
        .bind(self.key)
        .execute(tx.db())
        .await?;
        record_if_changed(tx, caller, cancelled.rows_affected());
        Ok(())
    }
}
