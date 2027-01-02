//! Invoices and credit notes, with numbers that have no gaps. Other modules use only [`api`].

pub mod api;
mod credit;
mod queries;
mod seller;
mod store;
mod write;

use customer::api::when_customer_exports;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::{Migrator, Module};
use sales::api::keep_address_of;

/// The module, for the list in `main`.
pub struct Invoicing;

impl Module for Invoicing {
    fn name(&self) -> &'static str {
        "invoicing"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "customer", "payment", "sales"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            when_customer_exports(queries::add),
            keep_address_of(store::still_waiting),
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const SELLER: &str = "/markets/{market}/seller";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::SetSeller>(
                Method::Put,
                SELLER,
                "Sets the seller who is on the invoices of a market",
            ),
            Endpoint::read(
                SELLER,
                "Shows the seller who is on the invoices of a market",
                view,
                queries::seller,
            ),
            Endpoint::list(
                "/documents",
                "Lists all invoices and credit notes",
                view,
                queries::list_documents,
            ),
            Endpoint::read(
                "/orders/{order}/documents",
                "Shows the invoices and credit notes of an order",
                view,
                queries::order,
            ),
            Endpoint::read(
                "/my-orders/{number}/documents",
                "Shows buyers the invoices and credit notes of their order",
                Access::Public,
                queries::own_order,
            ),
            Endpoint::list(
                "/waiting-orders",
                "Lists the orders that wait for an invoice, the oldest first",
                view,
                queries::list_waiting,
            ),
        ]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![Follower::of::<write::FollowOrders>()]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<write::WriteWaiting>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
