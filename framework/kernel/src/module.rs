use sqlx::migrate::Migrator;

/// A named part of the platform with its own storage.
pub trait Module: Send + Sync + 'static {
    /// A unique name. It is also the name of the module's PostgreSQL schema, so it must be 1 to 40
    /// lowercase letters, digits or underscores, and start with a letter.
    fn name(&self) -> &'static str;

    /// The names of the modules that must be set up before this one.
    fn needs(&self) -> &'static [&'static str] {
        &[]
    }

    /// The module's storage changes, usually `Some(sqlx::migrate!())`.
    fn migrations(&self) -> Option<Migrator> {
        None
    }
}
