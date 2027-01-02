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
            Endpoint::prepared::<api::PlaceOrder>(
                Method::Post,
                ORDERS,
                "Orders the cart of the caller",
            ),
            Endpoint::prepared::<api::PayOrder>(
                Method::Post,
                "/my-orders/{number}/payment",
                "Asks for the payment of an order of the caller, and finishes the order if there is a result",
            ),
            Endpoint::command::<api::CancelOwnOrder>(
                Method::Post,
                "/my-orders/{number}/cancel",
                "Cancels an order of the caller that is still pending",
            ),
            Endpoint::command::<api::CancelOrder>(
                Method::Post,
                "/orders/{order}/cancel",
                "Cancels an order that is pending or confirmed",
            ),
            Endpoint::read(
                "/my-orders/{number}",
                "Shows buyers one of their orders with its lines and state",
                Access::Public,
                queries::own_order,
            ),
            Endpoint::read(
                "/orders/{order}",
                "Shows an order with its lines, address, totals and state",
                view,
                queries::order,
            ),
            Endpoint::read(
                "/orders/{order}/calculation",
                "Explains how the totals of an order were calculated",
                view,
                calculation::calculation,
            ),
            Endpoint::list(
                "/orders",
                "Finds orders by number, email address, state, days or customer, the newest first",
                view,
                find::list_orders,
            ),
            Endpoint::read(
                "/sums",
                "Adds up the orders of some days: how many there are and what they cost, also grouped, such as by week and product",
                view,
                find::sums,
            ),
            Endpoint::list(
                "/orders-of-deleted-customers",
                "Lists the orders of deleted customers, the oldest first",
                view,
                data::list_tracked,
            ),
            Endpoint::read(
                "/orders-of-deleted-customers/old",
                "Shows how many old orders of deleted customers could be cleaned, and changes nothing",
                view,
                clean::preview,
            ),
            Endpoint::command::<api::CleanOldOrders>(
                Method::Post,
                "/orders-of-deleted-customers/clean",
                "Removes names and addresses from old orders of deleted customers",
            ),
            Endpoint::list(
                "/unpaid-orders",
                "Lists the orders that wait for their money, the oldest first",
                view,
                unpaid::list_unpaid,
            ),
            Endpoint::list(
                "/stuck-orders",
                "Lists the orders whose payment got stuck",
                view,
                recover::list_stuck,
            ),
            Endpoint::prepared::<api::RecoverOrder>(
                Method::Post,
                "/orders/{order}/recover",
                "Asks for the payment of a stuck order again, and finishes the order if there is a result",
            ),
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
