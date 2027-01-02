//! Staff, apps, agents, their roles and their access keys. The framework asks this module before each command what a caller may
//! do. It also signs staff in, and other modules can add steps to that. Other modules use only [`api`].

pub mod api;
mod code;
mod for_steps;
mod gate;
mod key;
mod login;
mod manage;
mod messenger;
mod operator;
mod queries;
mod sign_in;
mod staff;
mod step;

use std::sync::Arc;

use ecomminux_kernel::access::{Access, Gatekeeper, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Place;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::operator::OperatorCommand;
use ecomminux_kernel::service::Offer;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct AccessControl;

impl Module for AccessControl {
    fn name(&self) -> &'static str {
        "access"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::MANAGE]
    }
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> {
        Some(Arc::new(gate::Gate))
    }
    fn places(&self) -> Vec<Place> {
        vec![
            api::SIGN_IN_STEPS.into(),
            api::BEFORE_SIGN_IN.into(),
            api::BEFORE_PASSWORD.into(),
        ]
    }
    fn services(&self) -> Vec<Offer> {
        vec![api::MESSENGER.offer(Arc::new(messenger::Nobody))]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<code::SendCode>()]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let mut all = signing_in();
        all.extend(managing());
        all
    }
    fn operator_commands(&self) -> Vec<OperatorCommand> {
        vec![operator::add_owner(), operator::staff_code()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}

/// Everybody who gets through the proxy can call these.
fn signing_in() -> Vec<Endpoint> {
    const SESSIONS: &str = "/sessions";
    // Checking a password is slow on purpose, and nobody should be able to guess many.
    const PASSWORD: u32 = 50;
    let secret = "the answer has a secret";
    let ended = "a repeat has no sign-in any more";
    let all = vec![
        Endpoint::prepared_without_retry_key::<sign_in::SignIn>(Method::Post, SESSIONS, "Signs a staff member in with email address and password, and gives a session or asks for the next step", secret)
            .counts_as(PASSWORD),
        Endpoint::prepared_without_retry_key::<sign_in::AnswerStep>(
            Method::Post,
            "/sessions/steps", "Answers the next step of a sign-in, such as the code from a phone, and gives a session",
            secret,
        )
        .counts_as(PASSWORD),
        Endpoint::command_without_retry_key::<sign_in::SignOut>(Method::Delete, SESSIONS, "Signs the staff member of this session out", ended),
        Endpoint::command::<code::AskReset>(Method::Post, "/password-resets", "Sends a staff member a message with a code for a new password, and never says whether the address is known").counts_as(PASSWORD),
        Endpoint::prepared_without_retry_key::<code::ChoosePassword>(
            Method::Put,
            "/password", "Sets a new password with the code from a message",
            secret,
        )
        .counts_as(PASSWORD),
        Endpoint::read("/me", "Shows the staff member of this session, with their roles and permissions", Access::Public, queries::me),
    ];
    all.into_iter().map(Endpoint::for_staff).collect()
}

fn managing() -> Vec<Endpoint> {
    let manage = Access::Needs(&api::MANAGE);
    vec![
        Endpoint::read(
            "/permissions",
            "Lists all permissions that a role can have",
            manage,
            queries::permissions,
        ),
        Endpoint::list(
            "/roles",
            "Lists the roles and their permissions",
            manage,
            queries::roles,
        ),
        Endpoint::command::<api::AddRole>(Method::Post, "/roles", "Adds a role with permissions"),
        Endpoint::command::<api::EditRole>(
            Method::Put,
            "/roles/{role}",
            "Changes the name and the permissions of a role, for everybody who has it",
        ),
        Endpoint::command::<api::RemoveRole>(
            Method::Delete,
            "/roles/{role}",
            "Removes a role, and takes it away from everybody who has it",
        ),
        Endpoint::list(
            "/staff",
            "Lists the staff members and their roles",
            manage,
            queries::staff,
        ),
        Endpoint::command::<staff::InviteStaff>(
            Method::Post,
            "/staff",
            "Adds a staff member with roles, and sends the invitation",
        ),
        Endpoint::command::<staff::EditStaff>(
            Method::Patch,
            "/staff/{staff}",
            "Changes the details of a staff member",
        ),
        Endpoint::command::<staff::SendInvitation>(
            Method::Post,
            "/staff/{staff}/invitation",
            "Sends the invitation of a staff member again, and makes the one before useless",
        ),
        Endpoint::command::<api::GiveRole>(
            Method::Put,
            "/staff/{caller}/roles/{role}",
            "Gives a staff member, app or agent one more role",
        ),
        Endpoint::command::<api::TakeRole>(
            Method::Delete,
            "/staff/{caller}/roles/{role}",
            "Takes a role away from a staff member, app or agent",
        ),
        Endpoint::command::<api::SwitchOff>(
            Method::Post,
            "/staff/{caller}/switch-off",
            "Stops a staff member, app or agent, and signs them out everywhere",
        ),
        Endpoint::command::<api::SwitchOn>(
            Method::Post,
            "/staff/{caller}/switch-on",
            "Lets a stopped staff member, app or agent work again",
        ),
    ]
}
