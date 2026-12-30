//! What a cart costs with everything. Other modules use only [`api`].

pub mod api;
mod commands;
mod data;
mod join;
mod record;
mod store;
mod totals;

use customer::api::{when_customer_exports, when_customer_is_deleted, when_guest_signs_in};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Migrator, Module};
use schemars::JsonSchema;
use serde::Deserialize;

/// The module, for the list in `main`.
pub struct Checkout;

impl Module for Checkout {
    fn name(&self) -> &'static str {
        "checkout"
    }
    fn needs(&self) -> &'static [&'static str] {
        &[
            "cart",
            "catalog",
            "customer",
            "pricing",
            "promotion",
            "shipping",
            "tax",
        ]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            when_guest_signs_in(join::join),
            when_customer_exports(data::add),
            when_customer_is_deleted(data::delete),
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const CHANNEL: &str = "/channels/{channel}";
        const METHOD: &str = "/channels/{channel}/shipping_method";
        // Nobody should be able to guess many coupon codes.
        const GUESS: u32 = 50;
        vec![
            Endpoint::read(CHANNEL, Access::Public, read),
            Endpoint::command::<api::ForgetChoices>(Method::Delete, CHANNEL),
            Endpoint::command::<api::SetAddress>(Method::Put, "/channels/{channel}/address"),
            Endpoint::command::<api::SetShippingMethod>(Method::Put, METHOD),
            Endpoint::command::<api::SetCodes>(Method::Put, "/channels/{channel}/codes")
                .counts_as(GUESS),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}

#[derive(Deserialize, JsonSchema)]
struct OneChannel {
    channel: catalog::api::ChannelCode,
}

async fn read(read: Read<OneChannel>) -> Result<api::Totals, CommandError> {
    api::totals(&read.database, &read.caller, &read.input.channel).await
}
