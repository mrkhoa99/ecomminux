//! Staff, apps, agents, their roles and their access keys. The framework asks this module before each command what a caller may
//! do. Other modules use only [`api`].

pub mod api;
mod gate;
mod key;
mod manage;
mod operator;

use std::sync::Arc;

use ecomminux_kernel::access::{Gatekeeper, Permission};
use ecomminux_kernel::operator::OperatorCommand;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct AccessControl;

impl Module for AccessControl {
    fn name(&self) -> &'static str {
        "access"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::MANAGE]
    }
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> {
        Some(Arc::new(gate::Gate))
    }
    fn operator_commands(&self) -> Vec<OperatorCommand> {
        vec![operator::add_owner()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
