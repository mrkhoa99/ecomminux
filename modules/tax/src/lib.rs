//! How much tax is in an order. Other modules use only [`api`].

pub mod api;
mod calculate;
mod commands;
mod queries;
mod record;
mod store;
mod taxes;

use std::sync::Arc;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::service::Offer;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Taxes;

impl Module for Taxes {
    fn name(&self) -> &'static str {
        "tax"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "pricing"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::SetTaxRates>(Method::Put, "/countries/{country}"),
            Endpoint::read("/countries/{country}", view, queries::country),
            Endpoint::list("/countries", view, queries::list_countries),
            Endpoint::command::<api::SetTaxSettings>(Method::Put, "/markets/{market}"),
            Endpoint::read("/markets/{market}", view, queries::market),
            Endpoint::command::<api::SetProductTaxClass>(Method::Put, "/products"),
            Endpoint::read("/products", view, queries::products),
            Endpoint::read("/markets/{market}/tax", view, queries::try_lines),
        ]
    }
    fn services(&self) -> Vec<Offer> {
        vec![api::CALCULATION.offer(Arc::new(api::OwnTax))]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
