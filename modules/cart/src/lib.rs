//! Carts: what buyers want to order. Other modules use only [`api`].

pub mod api;
mod commands;
mod data;
mod join;
mod look;
mod queries;
mod store;

use customer::api::{when_customer_exports, when_customer_is_deleted, when_guest_signs_in};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::{Hook, Place};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Carts;

impl Module for Carts {
    fn name(&self) -> &'static str {
        "cart"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "customer", "inventory", "pricing"]
    }
    fn places(&self) -> Vec<Place> {
        vec![api::BEFORE_CHANGE_LINE.into()]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            when_guest_signs_in(join::join),
            when_customer_exports(data::add),
            when_customer_is_deleted(data::delete),
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const LINES: &str = "/channels/{channel}/lines";
        const LINE: &str = "/channels/{channel}/lines/{variant}";
        vec![
            Endpoint::read(
                "/channels/{channel}",
                "Shows the cart of the caller in a channel, with the IDs of its variants",
                Access::Public,
                queries::cart,
            ),
            Endpoint::command::<api::AddLine>(
                Method::Post,
                LINES,
                "Adds pieces of a variant to the cart",
            ),
            Endpoint::command::<api::EmptyCart>(
                Method::Delete,
                LINES,
                "Removes everything from the cart",
            ),
            Endpoint::command::<api::SetLine>(
                Method::Put,
                LINE,
                "Sets how many pieces of a variant are in the cart",
            ),
            Endpoint::command::<api::RemoveLine>(
                Method::Delete,
                LINE,
                "Removes a variant from the cart",
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
