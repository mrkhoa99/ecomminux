//! What a cart costs with everything. Other modules use only [`api`].

pub mod api;
mod commands;
mod record;
mod store;
mod totals;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::{Migrator, Module};
use serde::Deserialize;

/// The module, for the list in `main`.
pub struct Checkout;

impl Module for Checkout {
    fn name(&self) -> &'static str {
        "checkout"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["cart", "catalog", "pricing", "promotion", "shipping", "tax"]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const CHANNEL: &str = "/channels/{channel}";
        const METHOD: &str = "/channels/{channel}/shipping_method";
        vec![
            Endpoint::read(CHANNEL, Access::Public, read),
            Endpoint::command::<api::ForgetChoices>(Method::Delete, CHANNEL),
            Endpoint::command::<api::SetAddress>(Method::Put, "/channels/{channel}/address"),
            Endpoint::command::<api::SetShippingMethod>(Method::Put, METHOD),
            Endpoint::command::<api::SetCodes>(Method::Put, "/channels/{channel}/codes"),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}

#[derive(Deserialize)]
struct OneChannel {
    channel: i64,
}

async fn read(read: Read<OneChannel>) -> Result<api::Totals, CommandError> {
    api::totals(&read.database, &read.caller, read.input.channel).await
}
