use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{AssertSqlSafe, Executor};

use crate::access::{KERNEL_PERMISSIONS, Permission};
use crate::{ModuleState, Registry, Status};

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

/// The schema of the kernel's own tables. `Registry` refuses a module with this name.
const KERNEL: &str = "kernel";

/// Creates each module's schema and applies its storage changes, in order. The kernel's own storage
/// comes first. Several copies of the program can do this at the same time.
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
    set_up_schema(KERNEL, sqlx::migrate!("migrations/kernel"), pool)
        .await
        .map_err(|error| explain(KERNEL, error))?;
    notice_another_server(pool)
        .await
        .map_err(|error| explain(KERNEL, error.into()))?;
    save_permissions(KERNEL_PERMISSIONS, pool)
        .await
        .map_err(|error| explain(KERNEL, error.into()))?;
    if registry.shared_guards().gatekeeper.is_none() {
        tracing::warn!("no module knows staff, apps and agents, so they are all refused");
    }
    for module in registry.modules() {
        status.set(module.name(), ModuleState::SettingUp);
        if let Some(migrator) = module.migrations() {
            tracing::info!(module = module.name(), "setting up storage");
            set_up_schema(module.name(), migrator, pool)
                .await
                .map_err(|error| explain(module.name(), error))?;
        }
        save_permissions(module.permissions(), pool)
            .await
            .map_err(|error| explain(module.name(), error.into()))?;
        status.set(module.name(), ModuleState::Ready);
        tracing::info!(module = module.name(), "module ready");
    }
    Ok(())
}

/// After a backup is restored on another server, the transaction IDs in the change log mean nothing.
/// Readers would see no changes at all, so the log is emptied and every reader must rebuild.
async fn notice_another_server(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    // The row lock makes other copies wait, and they then find the new identity.
    let moved = sqlx::query(
        "UPDATE kernel.server SET identity = now.system_identifier
         FROM pg_control_system() now WHERE identity <> now.system_identifier",
    )
    .execute(&mut *transaction)
    .await?;
    if moved.rows_affected() > 0 {
        tracing::warn!("the database is on another server, so every reader must rebuild");
        sqlx::raw_sql(
            "TRUNCATE kernel.change;
             UPDATE kernel.reader SET state = 'must_rebuild', done = pg_current_snapshot(),
                 until = NULL, last_id = 0, moves = moves + 1;",
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await
}

/// Permissions that are no longer declared stay, because an older copy of the program may still run.
async fn save_permissions(permissions: &[Permission], pool: &PgPool) -> Result<(), sqlx::Error> {
    if permissions.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = permissions.iter().map(Permission::name).collect();
    let descriptions: Vec<_> = permissions.iter().map(Permission::description).collect();
    // Always in the same order, so that copies which start together do not block each other.
    sqlx::query(
        "INSERT INTO kernel.permission AS old (name, description)
         SELECT name, description FROM unnest($1::text[], $2::text[]) AS new (name, description)
         ORDER BY name
         ON CONFLICT (name) DO UPDATE SET description = excluded.description
         WHERE old.description <> excluded.description",
    )
    .bind(names)
    .bind(descriptions)
    .execute(pool)
    .await?;
    Ok(())
}

async fn set_up_schema(
    name: &'static str,
    mut migrator: Migrator,
    pool: &PgPool,
) -> Result<(), MigrateError> {
    // `Registry` has checked the name, so it is safe inside quotes.
    let schema = format!("\"{name}\"");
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
