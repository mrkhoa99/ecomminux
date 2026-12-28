//! What staff can change without a developer, and passwords for other companies. Other modules use only [`api`].

pub mod api;
mod declare;
mod manage;
mod read;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::api::Endpoint;
use ecomminux_kernel::hook::Place;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Settings;

impl Module for Settings {
    fn name(&self) -> &'static str {
        "setting"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        manage::endpoints()
    }
    fn places(&self) -> Vec<Place> {
        vec![declare::SETTINGS.into()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
