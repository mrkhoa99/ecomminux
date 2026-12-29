//! The audit record: who ran each command, for whom, and the result. Commands do nothing for it, because the framework
//! tells this module how each one ended. Other modules use only [`api`].

pub mod api;
mod endpoints;
mod keep;
mod operator;
mod read;
mod write;

use std::sync::Arc;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::api::Endpoint;
use ecomminux_kernel::operator::OperatorCommand;
use ecomminux_kernel::record::Recorder;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Audit;

impl Module for Audit {
    fn name(&self) -> &'static str {
        "audit"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        endpoints::endpoints()
    }
    fn recorder(&self) -> Option<Arc<dyn Recorder>> {
        Some(Arc::new(write::Entries))
    }
    fn operator_commands(&self) -> Vec<OperatorCommand> {
        vec![operator::command()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
