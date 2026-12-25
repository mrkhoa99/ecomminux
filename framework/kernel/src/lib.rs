//! The contract that every ecomminux module follows, and the code that sets modules up.

pub mod access;
pub mod api;
pub mod audit;
pub mod change;
pub mod command;
mod module;
pub mod money;
mod registry;
mod setup;
mod status;

pub use module::Module;
pub use registry::{Registry, RegistryError};
pub use setup::{SetupError, set_up};
pub use sqlx::migrate::Migrator;
pub use status::{ModuleState, ModuleStatus, Status};
