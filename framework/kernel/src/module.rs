use sqlx::migrate::Migrator;

use crate::access::Permission;
use crate::api::Endpoint;

/// A named part of the platform with its own storage.
pub trait Module: Send + Sync + 'static {
    /// A unique name. It is also the name of the module's PostgreSQL schema, so it must be 1 to 40
    /// lowercase letters, digits or underscores, and start with a letter.
    fn name(&self) -> &'static str;

    /// The names of the modules that must be set up before this one.
    fn needs(&self) -> &'static [&'static str] {
        &[]
    }

    /// The permissions that the module's commands and reads need. Each name starts with the name of the
    /// module, such as `catalog.edit`.
    fn permissions(&self) -> &'static [Permission] {
        &[]
    }

    /// What clients can call, below `/v1/<module>`.
    fn endpoints(&self) -> Vec<Endpoint> {
        Vec::new()
    }

    /// The module's storage changes, usually `Some(sqlx::migrate!())`.
    fn migrations(&self) -> Option<Migrator> {
        None
    }
}
