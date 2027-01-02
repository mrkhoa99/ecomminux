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
            Endpoint::command::<api::AddLocation>(
                Method::Post,
                "/locations",
                "Adds a location with goods, such as a warehouse or a store",
            ),
            Endpoint::command::<api::EditLocation>(
                Method::Put,
                "/locations/{id}",
                "Changes the name of a location",
            ),
            Endpoint::list(
                "/locations",
                "Lists the locations with goods, such as warehouses and stores",
                view,
                queries::list_locations,
            ),
            Endpoint::command::<api::CountStock>(
                Method::Put,
                "/locations/{id}/levels",
                "Saves how many pieces were counted at a location",
            ),
            Endpoint::command::<api::CorrectStock>(
                Method::Post,
                "/locations/{id}/changes",
                "Adds pieces to the stock of a location, or takes them away",
            ),
            Endpoint::list(
                "/locations/{id}/levels",
                "Lists how many pieces of each variant are at a location",
                view,
                queries::list_levels,
            ),
            Endpoint::command::<api::SetMarketLocations>(
                Method::Put,
                "/markets/{market}/locations",
                "Sets from which locations the orders of a market are sent",
            ),
            Endpoint::read(
                "/markets/{market}/locations",
                "Shows from which locations the orders of a market are sent",
                view,
                queries::market_locations,
            ),
            Endpoint::list(
                "/locations/{id}/variants/{variant}/reservations",
                "Lists the orders that hold pieces of a variant at a location",
                view,
                queries::list_reservations,
            ),
            Endpoint::read(
                "/products/{id}/levels",
                "Shows how many pieces of each variant of a product are at each location",
                view,
                queries::levels_of_product,
            ),
            Endpoint::list(
                "/variants/{variant}/changes",
                "Lists what has changed the stock of a variant, such as orders and counts",
                view,
                queries::list_changes,
            ),
            Endpoint::file::<api::LoadStock>(
                Method::Post,
                "/levels",
                "Sets the stock of many variants from a file",
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
