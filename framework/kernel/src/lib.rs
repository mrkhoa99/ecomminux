//! The contract that every ecomminux module follows, and the code that sets modules up.

pub mod access;
pub mod api;
pub mod cache;
pub mod change;
pub mod command;
pub mod email;
pub mod encryption;
pub mod file;
pub mod hook;
pub mod index;
pub mod job;
pub mod log;
mod module;
pub mod money;
pub mod operator;
mod panic;
pub mod password;
pub mod record;
mod registry;
pub mod report;
mod round;
pub mod secret;
pub mod service;
mod setup;
mod status;

pub use module::Module;
#[doc(hidden)]
pub use panic::without_panic;
pub use registry::{Registry, RegistryError, is_module_name};
pub use round::Round;
pub use setup::{SetupError, set_up};
pub use sqlx::migrate::Migrator;
pub use status::{ModuleState, ModuleStatus, Status};
