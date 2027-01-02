//! Accounts of customers. Other modules use only [`api`].

mod address;
pub mod api;
mod data;
mod details;
mod group;
mod guest;
mod messenger;
mod password;
mod queries;
mod register;
mod reset;
mod session;
mod sign_in;
mod store;

use std::sync::Arc;

use ecomminux_kernel::access::{Access, Permission, Sessions};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Place;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::service::Offer;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Customers;

impl Module for Customers {
    fn name(&self) -> &'static str {
        "customer"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT, api::EXPORT, api::DELETE]
    }
    fn places(&self) -> Vec<Place> {
        vec![
            guest::MOVES.into(),
            data::EXPORTS.into(),
            data::DELETIONS.into(),
        ]
    }
    fn services(&self) -> Vec<Offer> {
        vec![api::MESSENGER.offer(Arc::new(messenger::Nobody))]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const SESSIONS: &str = "/sessions";
        // Checking a password is slow on purpose, and nobody should be able to guess many.
        const PASSWORD: u32 = 50;
        let view = Access::Needs(&api::VIEW);
        let secret = "the answer has a secret";
        let ended = "a repeat has no session any more";
        vec![
            Endpoint::prepared_without_retry_key::<register::Register>(
                Method::Post,
                "/accounts", "Makes an account for a customer",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<sign_in::SignIn>(Method::Post, SESSIONS, "Signs a customer in with email address and password, and gives a session", secret)
                .counts_as(PASSWORD),
            Endpoint::command_without_retry_key::<sign_in::SignOut>(
                Method::Delete,
                SESSIONS, "Signs the customer of this session out",
                ended,
            ),
            Endpoint::command::<reset::AskReset>(Method::Post, "/password-resets", "Sends a customer a message with a code for a new password, and never says whether the address is known")
                .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<reset::ChoosePassword>(
                Method::Put,
                "/password", "Sets a new password with the code from a message",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::read("/me", "Shows the customer who is signed in", Access::Public, queries::me),
            Endpoint::command::<details::ChangeName>(Method::Put, "/me", "Changes the name of the customer who is signed in"),
            Endpoint::prepared_without_retry_key::<details::ChangePassword>(
                Method::Put,
                "/me/password", "Changes the password of the customer who is signed in",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<details::AskEmailChange>(
                Method::Post,
                "/me/email-changes", "Sends a message to a new email address of the customer who is signed in, to confirm it",
                "the request has a password, and nothing of it is saved",
            )
            .counts_as(PASSWORD),
            Endpoint::command::<details::ConfirmEmail>(Method::Put, "/me/email", "Changes the email address of the customer who is signed in, with the code from a message"),
            // Reads many tables.
            Endpoint::read("/me/data", "Gives customers a copy of everything that the shop knows about them", Access::Public, data::own_data).counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<data::DeleteOwnAccount>(
                Method::Delete,
                "/me", "Deletes the account of the customer who is signed in",
                "a repeat has no customer any more",
            )
            .counts_as(PASSWORD),
            Endpoint::list("/accounts", "Finds customers by email address or group", view, queries::list_customers),
            Endpoint::read("/accounts/{id}", "Shows one customer", view, queries::one_customer),
            Endpoint::read(
                "/accounts/{id}/data", "Gives a copy of everything that the shop knows about a customer",
                Access::Needs(&api::EXPORT),
                data::data_of,
            ),
            Endpoint::command::<api::DeleteCustomer>(Method::Delete, "/accounts/{id}", "Deletes the account of a customer, which cannot be undone"),
            Endpoint::read("/accounts/{id}/addresses", "Shows the saved addresses of a customer", view, queries::addresses_of),
            Endpoint::read("/addresses", "Shows the saved addresses of the customer who is signed in", Access::Public, queries::own_addresses),
            Endpoint::command::<address::AddAddress>(Method::Post, "/addresses", "Saves an address of the customer who is signed in"),
            Endpoint::command::<address::EditAddress>(Method::Put, "/addresses/{id}", "Replaces a saved address of the customer who is signed in"),
            Endpoint::command::<address::DeleteAddress>(Method::Delete, "/addresses/{id}", "Deletes a saved address of the customer who is signed in"),
            Endpoint::list("/groups", "Lists the groups of customers", view, queries::list_groups),
            Endpoint::command::<api::AddGroup>(Method::Post, "/groups", "Adds a group of customers"),
            Endpoint::command::<api::EditGroup>(Method::Put, "/groups/{id}", "Changes the name of a group of customers"),
            Endpoint::command::<api::DeleteGroup>(Method::Delete, "/groups/{id}", "Deletes a group that has no customers"),
            Endpoint::command::<api::SetGroup>(Method::Put, "/group-members", "Puts customers in a group, and takes them out of the one before"),
        ]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<reset::SendReset>(),
            JobKind::of::<details::SendEmailLink>(),
            JobKind::of::<details::WarnOldEmail>(),
        ]
    }
    fn sessions(&self) -> Option<Arc<dyn Sessions>> {
        Some(Arc::new(session::Desk))
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
