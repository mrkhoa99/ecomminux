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
                "/accounts",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<sign_in::SignIn>(Method::Post, SESSIONS, secret)
                .counts_as(PASSWORD),
            Endpoint::command_without_retry_key::<sign_in::SignOut>(
                Method::Delete,
                SESSIONS,
                ended,
            ),
            Endpoint::command::<reset::AskReset>(Method::Post, "/password-resets")
                .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<reset::ChoosePassword>(
                Method::Put,
                "/password",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::read("/me", Access::Public, queries::me),
            Endpoint::command::<details::ChangeName>(Method::Put, "/me"),
            Endpoint::prepared_without_retry_key::<details::ChangePassword>(
                Method::Put,
                "/me/password",
                secret,
            )
            .counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<details::AskEmailChange>(
                Method::Post,
                "/me/email-changes",
                "the request has a password, and nothing of it is saved",
            )
            .counts_as(PASSWORD),
            Endpoint::command::<details::ConfirmEmail>(Method::Put, "/me/email"),
            // Reads many tables.
            Endpoint::read("/me/data", Access::Public, data::own_data).counts_as(PASSWORD),
            Endpoint::prepared_without_retry_key::<data::DeleteOwnAccount>(
                Method::Delete,
                "/me",
                "a repeat has no customer any more",
            )
            .counts_as(PASSWORD),
            Endpoint::list("/accounts", view, queries::list_customers),
            Endpoint::read("/accounts/{id}", view, queries::one_customer),
            Endpoint::read(
                "/accounts/{id}/data",
                Access::Needs(&api::EXPORT),
                data::data_of,
            ),
            Endpoint::command::<api::DeleteCustomer>(Method::Delete, "/accounts/{id}"),
            Endpoint::read("/accounts/{id}/addresses", view, queries::addresses_of),
            Endpoint::read("/addresses", Access::Public, queries::own_addresses),
            Endpoint::command::<address::AddAddress>(Method::Post, "/addresses"),
            Endpoint::command::<address::EditAddress>(Method::Put, "/addresses/{id}"),
            Endpoint::command::<address::DeleteAddress>(Method::Delete, "/addresses/{id}"),
            Endpoint::list("/groups", view, queries::list_groups),
            Endpoint::command::<api::AddGroup>(Method::Post, "/groups"),
            Endpoint::command::<api::EditGroup>(Method::Put, "/groups/{id}"),
            Endpoint::command::<api::DeleteGroup>(Method::Delete, "/groups/{id}"),
            Endpoint::command::<api::SetGroup>(Method::Put, "/group-members"),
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
