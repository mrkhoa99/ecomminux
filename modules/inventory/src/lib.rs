//! Stock: how many pieces of a variant are at each location. Other modules use only [`api`].

mod allocate;
pub mod api;
mod check;
mod levels;
mod load;
mod locations;
mod markets;
mod queries;
mod reservations;
mod store;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Inventory;

impl Module for Inventory {
    fn name(&self) -> &'static str {
        "inventory"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT, api::MANAGE_LOCATIONS]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::AddLocation>(Method::Post, "/locations"),
            Endpoint::command::<api::EditLocation>(Method::Put, "/locations/{id}"),
            Endpoint::list("/locations", view, queries::list_locations),
            Endpoint::command::<api::CountStock>(Method::Put, "/locations/{id}/levels"),
            Endpoint::command::<api::CorrectStock>(Method::Post, "/locations/{id}/changes"),
            Endpoint::list("/locations/{id}/levels", view, queries::list_levels),
            Endpoint::command::<api::SetMarketLocations>(
                Method::Put,
                "/markets/{market}/locations",
            ),
            Endpoint::read(
                "/markets/{market}/locations",
                view,
                queries::market_locations,
            ),
            Endpoint::list(
                "/locations/{id}/variants/{variant}/reservations",
                view,
                queries::list_reservations,
            ),
            Endpoint::read("/products/{id}/levels", view, queries::levels_of_product),
            Endpoint::list("/variants/{variant}/changes", view, queries::list_changes),
            Endpoint::file::<api::LoadStock>(Method::Post, "/levels"),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
