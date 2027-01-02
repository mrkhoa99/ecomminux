//! Parcels: what has left the shop for an order, and what is still to send. Other modules use only [`api`].

pub mod api;
mod open;
mod parcels;
mod queries;
mod send;
mod store;

use customer::api::when_customer_exports;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Migrator, Module};
use sales::api::{BEFORE_CANCEL, keep_address_of};

/// The module, for the list in `main`.
pub struct Fulfilment;

impl Module for Fulfilment {
    fn name(&self) -> &'static str {
        "fulfilment"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["customer", "inventory", "payment", "sales"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::SEND]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            Hook::check(&BEFORE_CANCEL, parcels::no_parcel_is_away),
            when_customer_exports(queries::add),
            keep_address_of(store::still_open),
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const PARCELS: &str = "/orders/{order}/parcels";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::prepared::<api::SendParcel>(
                Method::Post,
                PARCELS,
                "Sends pieces of an order as a parcel from a location",
            ),
            Endpoint::command::<api::EditParcel>(
                Method::Put,
                "/parcels/{parcel}",
                "Changes who brings a parcel, and its tracking number",
            ),
            Endpoint::command::<api::ReturnParcel>(
                Method::Post,
                "/parcels/{parcel}/return",
                "Takes a parcel back that has come back",
            ),
            Endpoint::read(
                PARCELS,
                "Shows the parcels of an order, and what was not sent yet",
                view,
                queries::order,
            ),
            Endpoint::read(
                "/my-orders/{number}/parcels",
                "Shows buyers the parcels of their order, and what was not sent yet",
                Access::Public,
                queries::own_order,
            ),
            Endpoint::list(
                "/open-orders",
                "Lists the orders that are not sent completely, the oldest first",
                view,
                queries::list_open,
            ),
        ]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![Follower::of::<open::FollowOrders>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
