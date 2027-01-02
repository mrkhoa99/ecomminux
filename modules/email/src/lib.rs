//! Sends the messages of the shop as emails, through the mail server of the merchant. Other modules use only [`api`].

pub mod api;
mod send;
mod settings;
mod trial;

use std::sync::Arc;

use access::api::MESSENGER as STAFF_MESSENGER;
use customer::api::MESSENGER;
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Permission;
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::service::Replacement;
use setting::api::add_settings;

/// The module, for the list in `main`.
pub struct Emails;

impl Module for Emails {
    fn name(&self) -> &'static str {
        "email"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access", "catalog", "customer", "setting"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::EDIT_SERVER, api::EDIT_RESET, api::SEND_TRIAL]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![Endpoint::prepared::<trial::SendTrial>(
            Method::Post,
            "/trials",
            "Sends an email to the staff member of this session, to see whether the mail server works",
        )]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_settings(settings::all())]
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![
            MESSENGER.replace(Arc::new(send::Mailer)),
            STAFF_MESSENGER.replace(Arc::new(send::Mailer)),
        ]
    }
}
