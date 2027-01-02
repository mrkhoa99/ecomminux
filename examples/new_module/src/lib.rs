//! What the module does. Other modules use only [`api`].

pub mod api;
mod commands;
mod queries;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list of the shop.
pub struct NewModule;

impl Module for NewModule {
    fn name(&self) -> &'static str {
        "new_module"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::AddItem>(Method::Post, "/items", "Adds an item"),
            Endpoint::list("/items", "Lists the items", view, queries::list_items),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
