//! Accounts of customers. Other modules use only [`api`].

pub mod api;
mod messenger;
mod password;
mod queries;
mod register;
mod reset;
mod sign_in;
mod store;

use std::sync::Arc;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};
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
    fn services(&self) -> Vec<Offer> {
        vec![api::MESSENGER.offer(Arc::new(messenger::Nobody))]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const SESSIONS: &str = "/sessions";
        let secret = "the answer has a secret";
        let ended = "a repeat has no session any more";
        vec![
            Endpoint::prepared_without_retry_key::<register::Register>(
                Method::Post,
                "/accounts",
                secret,
            ),
            Endpoint::prepared_without_retry_key::<sign_in::SignIn>(Method::Post, SESSIONS, secret),
            Endpoint::command_without_retry_key::<sign_in::SignOut>(
                Method::Delete,
                SESSIONS,
                ended,
            ),
            Endpoint::command::<reset::AskReset>(Method::Post, "/password-resets"),
            Endpoint::prepared_without_retry_key::<reset::ChoosePassword>(
                Method::Put,
                "/password",
                secret,
            ),
            Endpoint::read("/me", Access::Public, queries::me),
        ]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<reset::SendReset>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
