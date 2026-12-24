use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{AssertSqlSafe, Executor};

use crate::{Module, ModuleState, Registry, Status};

/// A problem while setting up storage. Changes applied before it stay applied.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("cannot connect to the database: {0}")]
    Connect(#[source] sqlx::Error),
    #[error(
        "module \"{module}\", storage change {change}: the file was edited after it was applied. \
         Restore it and add a new change instead"
    )]
    ChangeEdited { module: &'static str, change: i64 },
    #[error(
        "module \"{module}\", storage change {change}: the database has this change, but the \
         program does not know it. The program may be older than the database"
    )]
    ChangeUnknown { module: &'static str, change: i64 },
    #[error("module \"{module}\", storage change {change} failed: {source}")]
    ChangeFailed {
        module: &'static str,
        change: i64,
        source: sqlx::Error,
    },
    #[error("module \"{module}\": cannot set up storage: {source}")]
    Other {
        module: &'static str,
        source: MigrateError,
    },
}

/// Creates each module's schema and applies its storage changes, in order. Several copies of the
/// program can do this at the same time.
pub async fn set_up(
    registry: &Registry,
    database: &PgConnectOptions,
    status: &Status,
) -> Result<(), SetupError> {
    // When a change fails, sqlx does not release its lock, and other copies would wait forever. The
    // lock ends with the connection, so setup uses its own connection and always closes it. It must
    // be a single one, because `search_path` belongs to the connection too.
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(database.clone())
        .await
        .map_err(SetupError::Connect)?;
    let result = set_up_all(registry, &pool, status).await;
    pool.close().await;
    result
}

async fn set_up_all(registry: &Registry, pool: &PgPool, status: &Status) -> Result<(), SetupError> {
    for module in registry.modules() {
        status.set(module.name(), ModuleState::SettingUp);
        if let Some(migrator) = module.migrations() {
            tracing::info!(module = module.name(), "setting up storage");
            set_up_module(module, migrator, pool)
                .await
                .map_err(|error| explain(module.name(), error))?;
        }
        status.set(module.name(), ModuleState::Ready);
        tracing::info!(module = module.name(), "module ready");
    }
    Ok(())
}

async fn set_up_module(
    module: &dyn Module,
    mut migrator: Migrator,
    pool: &PgPool,
) -> Result<(), MigrateError> {
    // `Registry` has checked the name, so it is safe inside quotes.
    let schema = format!("\"{}\"", module.name());
    pool.execute(AssertSqlSafe(format!("SET search_path TO {schema}")))
        .await?;
    migrator.dangerous_set_table_name(format!("{schema}._migrations"));
    migrator.create_schema(schema);
    migrator.run(pool).await
}

fn explain(module: &'static str, error: MigrateError) -> SetupError {
    match error {
        MigrateError::VersionMismatch(change) => SetupError::ChangeEdited { module, change },
        MigrateError::VersionMissing(change) => SetupError::ChangeUnknown { module, change },
        MigrateError::ExecuteMigration(source, change) => SetupError::ChangeFailed {
            module,
            change,
            source,
        },
        source => SetupError::Other { module, source },
    }
}
