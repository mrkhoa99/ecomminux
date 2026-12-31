//! What buyers have ordered. Other modules use only [`api`].

pub mod api;
mod calculation;
mod cancel;
mod clean;
mod currency;
mod data;
mod find;
mod finish;
mod number;
mod place;
mod queries;
mod recover;
mod store;
mod unpaid;

use catalog::api::BEFORE_CHANGE_CURRENCY;
use customer::api::{when_customer_exports, when_customer_is_deleted};
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::hook::{Hook, Place};
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Sales;

impl Module for Sales {
    fn name(&self) -> &'static str {
        "sales"
    }
    fn needs(&self) -> &'static [&'static str] {
        &[
            "cart",
            "catalog",
            "checkout",
            "customer",
            "inventory",
            "payment",
            "promotion",
        ]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT, api::CANCEL, api::CLEAN]
    }
    fn places(&self) -> Vec<Place> {
        vec![cancel::BEFORE_CANCEL.into(), clean::NEEDED.into()]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            Hook::check(&BEFORE_CHANGE_CURRENCY, currency::is_unused),
            when_customer_exports(data::add),
            when_customer_is_deleted(data::track),
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const ORDERS: &str = "/channels/{channel}/orders";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::prepared::<api::PlaceOrder>(Method::Post, ORDERS),
            Endpoint::prepared::<api::PayOrder>(Method::Post, "/my-orders/{number}/payment"),
            Endpoint::command::<api::CancelOwnOrder>(Method::Post, "/my-orders/{number}/cancel"),
            Endpoint::command::<api::CancelOrder>(Method::Post, "/orders/{order}/cancel"),
            Endpoint::read("/my-orders/{number}", Access::Public, queries::own_order),
            Endpoint::read("/orders/{order}", view, queries::order),
            Endpoint::read(
                "/orders/{order}/calculation",
                view,
                calculation::calculation,
            ),
            Endpoint::list("/orders", view, find::list_orders),
            Endpoint::read("/sums", view, find::sums),
            Endpoint::list("/orders-of-deleted-customers", view, data::list_tracked),
            Endpoint::read("/orders-of-deleted-customers/old", view, clean::preview),
            Endpoint::command::<api::CleanOldOrders>(
                Method::Post,
                "/orders-of-deleted-customers/clean",
            ),
            Endpoint::list("/unpaid-orders", view, unpaid::list_unpaid),
            Endpoint::list("/stuck-orders", view, recover::list_stuck),
            Endpoint::prepared::<api::RecoverOrder>(Method::Post, "/orders/{order}/recover"),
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
