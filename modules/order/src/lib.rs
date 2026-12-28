//! What buyers have ordered. Other modules use only [`api`].

pub mod api;
mod finish;
mod number;
mod place;
mod queries;
mod recover;
mod store;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::job::JobKind;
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
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const ORDERS: &str = "/channels/{channel}/orders";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::prepared::<api::PlaceOrder>(Method::Post, ORDERS),
            Endpoint::prepared::<api::PayOrder>(Method::Post, "/orders/{number}/payment"),
            Endpoint::read("/orders/{number}", Access::Public, queries::own_order),
            Endpoint::read("/purchases/{order}", view, queries::order),
            Endpoint::list("/purchases", view, queries::list_orders),
            Endpoint::list("/stuck", view, recover::list_stuck),
            Endpoint::prepared::<api::RecoverOrder>(Method::Post, "/purchases/{order}/recover"),
        ]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![
            Follower::of::<finish::FollowPayments>(),
            Follower::of::<recover::FollowOrders>(),
        ]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<finish::FinishJob>(),
            JobKind::of::<recover::WatchJob>(),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
