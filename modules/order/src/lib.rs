//! What buyers have ordered. Other modules use only [`api`].

pub mod api;
mod number;
mod place;
mod queries;
mod store;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Orders;

impl Module for Orders {
    fn name(&self) -> &'static str {
        "order"
    }
    fn needs(&self) -> &'static [&'static str] {
        &[
            "cart",
            "catalog",
            "checkout",
            "inventory",
            "payment",
            "promotion",
        ]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const ORDERS: &str = "/channels/{channel}/orders";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::prepared::<api::PlaceOrder>(Method::Post, ORDERS),
            Endpoint::read("/orders/{number}", Access::Public, queries::own_order),
            Endpoint::read("/purchases/{order}", view, queries::order),
            Endpoint::list("/purchases", view, queries::list_orders),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
