//! Files that buyers download after they have paid. Other modules use only [`api`].

pub mod api;
mod files;
mod queries;
mod start;
mod store;

use catalog::api::add_delivery_kind;
use customer::api::when_customer_exports;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::file::Accept;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Downloads;

impl Module for Downloads {
    fn name(&self) -> &'static str {
        "download"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "customer", "payment", "sales"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT, api::RENEW]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![
            add_delivery_kind(api::DOWNLOAD),
            when_customer_exports(queries::add),
        ]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::private(api::PRODUCT_FILE, start::may_read)]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        const VARIANT: &str = "/variants/{variant}";
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::SetFiles>(Method::Put, VARIANT),
            Endpoint::read(VARIANT, view, queries::variant),
            Endpoint::read("/orders/{order}/files", view, queries::order),
            Endpoint::command::<api::RenewDownloads>(Method::Post, "/orders/{order}/renewal"),
            Endpoint::read(
                "/my-orders/{number}/files",
                Access::Public,
                queries::own_order,
            ),
            Endpoint::prepared::<api::StartDownload>(
                Method::Post,
                "/my-orders/{number}/files/{file}/download",
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
