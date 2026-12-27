//! Prices: what a variant costs in each market. Other modules use only [`api`].

pub mod api;
mod check;
mod commands;
mod load;
mod queries;
mod store;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Pricing;

impl Module for Pricing {
    fn name(&self) -> &'static str {
        "pricing"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::SetBasePrices>(Method::Put, "/markets/{market}/base-prices"),
            Endpoint::file::<api::LoadBasePrices>(Method::Post, "/base-prices"),
            Endpoint::read(
                "/products/{id}/base-prices",
                view,
                queries::prices_of_product,
            ),
            Endpoint::list(
                "/markets/{market}/missing-prices",
                view,
                queries::list_missing_prices,
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
