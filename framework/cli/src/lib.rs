//! Starts an ecomminux project. A project's `main` calls [`run`] with its list of modules.

mod audit;
mod config;
mod hooks;
mod ops;

use std::future::Future;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use axum::Router;
use clap::Parser;
use ecomminux_http::Api;
use ecomminux_kernel::access::{AddOwner, Caller};
use ecomminux_kernel::command::{CommandError, Database, Problem};
use ecomminux_kernel::{Module, Registry, SetupError, Status, set_up};
use sqlx::postgres::{PgConnectOptions, PgConnection};
use sqlx::{ConnectOptions, Connection};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tracing_subscriber::EnvFilter;

use config::{AddOwnerArgs, AuditArgs, Cli, Command, RunArgs};
use ops::Ops;

const RETRY_EVERY: Duration = Duration::from_millis(500);
const STOP_WITHIN: Duration = Duration::from_secs(10);

/// Exit code for a mistake in the module list or the settings. clap uses the same one.
const MISTAKE: u8 = 2;

#[derive(Debug, thiserror::Error)]
enum RunError {
    #[error("cannot open {address}: {source}")]
    Listen {
        address: SocketAddr,
        source: io::Error,
    },
    #[error("the database did not answer within {} seconds: {last}", .waited.as_secs())]
    DatabaseUnavailable { waited: Duration, last: String },
    #[error("cannot connect to the database: {0}")]
    Database(#[source] sqlx::Error),
    #[error(transparent)]
    Setup(#[from] SetupError),
    #[error("{}", explain(.0))]
    Command(#[from] CommandError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// The problems of invalid input are more useful than "the input is not valid".
fn explain(error: &CommandError) -> String {
    match error {
        CommandError::Invalid(problems) => {
            let problem = |p: &Problem| format!("{}: {}", p.field, p.message);
            problems.iter().map(problem).collect::<Vec<_>>().join(", ")
        }
        other => other.to_string(),
    }
}

/// Reads the settings, sets up the modules and runs until the process is told to stop.
pub fn run(modules: Vec<Box<dyn Module>>) -> ExitCode {
    let command = Cli::parse().command;
    let registry = match Registry::new(modules) {
        Ok(registry) => registry,
        Err(error) => return fail(&error, MISTAKE),
    };
    let database = match &command {
        Command::Run(args) => &args.database,
        Command::AddOwner(args) => &args.database,
        Command::Audit(args) => &args.database,
        Command::Hooks => {
            return match hooks::print(registry.hooks(), &mut io::stdout().lock()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(&error, 1),
            };
        }
    };
    let database = match database.options() {
        Ok(database) => database,
        Err(error) => return fail(&error, MISTAKE),
    };
    let api = match Api::new(&registry) {
        Ok(api) => api,
        Err(error) => return fail(&error, MISTAKE),
    };

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .init();

    let result = tokio::runtime::Runtime::new()
        .map_err(RunError::from)
        .and_then(|runtime| match command {
            Command::Run(args) => runtime.block_on(start(args, registry, api, database)),
            Command::AddOwner(args) => runtime.block_on(add_owner(args, registry, database)),
            Command::Audit(args) => runtime.block_on(show_audit(args, registry, database)),
            Command::Hooks => Ok(()), // Done above, without a database.
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error, 1),
    }
}

fn fail(error: &dyn std::error::Error, code: u8) -> ExitCode {
    eprintln!("error: {error}");
    ExitCode::from(code)
}

async fn add_owner(
    args: AddOwnerArgs,
    registry: Registry,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    wait_for_database(&database, args.database.wait()).await?;
    set_up(&registry, &database, &Status::new(&registry)).await?;
    let caller = Caller::system("add_owner");
    let owner = AddOwner { name: args.name };
    let id = Database::new(database, &registry)
        .execute(&caller, &owner)
        .await?;
    println!("{id}");
    Ok(())
}

async fn show_audit(
    args: AuditArgs,
    registry: Registry,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    wait_for_database(&database, args.database.wait()).await?;
    set_up(&registry, &database, &Status::new(&registry)).await?;
    let caller = Caller::system("audit");
    let entries = Database::new(database, &registry)
        .audit(&caller, &args.search())
        .await?;
    let mut out = io::stdout().lock();
    for entry in &entries {
        writeln!(out, "{}", audit::line(entry))?;
    }
    Ok(())
}

async fn start(
    args: RunArgs,
    registry: Registry,
    api: Api,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    let stop_signal = stop_signal()?;
    tokio::pin!(stop_signal);
    let (stop, stopped) = watch::channel(false);
    hooks::warn(registry.hooks());
    let mut servers = JoinSet::new();

    // Opened first, so an operator can see a start that is slow or waiting.
    let status = Status::new(&registry);
    let ops = ops::router(Ops {
        role: args.role,
        status: status.clone(),
        database: Database::new(database.clone(), &registry),
    });
    serve(&mut servers, "operator", args.ops_listen, ops, &stopped).await?;

    let set_up = async {
        wait_for_database(&database, args.database.wait()).await?;
        set_up(&registry, &database, &status).await?;
        Ok::<_, RunError>(())
    };
    tokio::select! {
        result = set_up => result?,
        () = &mut stop_signal => return Ok(()),
    }

    // Spec F8 adds the background work here.
    if args.role.answers_requests() {
        // Nobody waits longer for a read, so PostgreSQL must stop it too. Commands set their own limit.
        let database = database.options([("statement_timeout", "30s")]);
        let router = api.router(Database::new(database, &registry));
        serve(&mut servers, "public", args.listen, router, &stopped).await?;
    }
    tracing::info!(role = ?args.role, "ready");

    stop_signal.await;
    tracing::info!("stopping");
    stop.send_replace(true);
    let all_stopped = async { while servers.join_next().await.is_some() {} };
    if timeout(STOP_WITHIN, all_stopped).await.is_err() {
        tracing::warn!("some requests did not finish in time");
    }
    Ok(())
}

/// Listens on an address, and stops when `stopped` becomes true.
async fn serve(
    servers: &mut JoinSet<io::Result<()>>,
    name: &'static str,
    address: SocketAddr,
    router: Router,
    stopped: &watch::Receiver<bool>,
) -> Result<(), RunError> {
    let failed = |source| RunError::Listen { address, source };
    let listener = TcpListener::bind(address).await.map_err(failed)?;
    let address = listener.local_addr().map_err(failed)?;
    tracing::info!(%address, "{name} address open");
    let mut stopped = stopped.clone();
    let stop = async move {
        // An error means that the sender is gone, which also means stop.
        let _ = stopped.wait_for(|stopped| *stopped).await;
    };
    servers.spawn(
        axum::serve(listener, router)
            .with_graceful_shutdown(stop)
            .into_future(),
    );
    Ok(())
}

/// Tries until the database answers. A wrong password or name fails at once, because waiting does not
/// help.
async fn wait_for_database(database: &PgConnectOptions, wait: Duration) -> Result<(), RunError> {
    let deadline = Instant::now() + wait;
    let mut last = "no answer".to_owned();
    loop {
        match timeout_at(deadline, database.connect()).await {
            Ok(Ok(connection)) => {
                let _ = PgConnection::close(connection).await;
                return Ok(());
            }
            Ok(Err(error)) if !is_temporary(&error) => return Err(RunError::Database(error)),
            Ok(Err(error)) => last = error.to_string(),
            Err(_) => {}
        }
        if Instant::now() + RETRY_EVERY >= deadline {
            return Err(RunError::DatabaseUnavailable { waited: wait, last });
        }
        tracing::warn!("waiting for the database: {last}");
        sleep(RETRY_EVERY).await;
    }
}

fn is_temporary(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Io(_) => true,
        // Starting up or shutting down, and too many connections.
        sqlx::Error::Database(error) => matches!(
            error.code().as_deref(),
            Some("57P01" | "57P02" | "57P03" | "53300")
        ),
        _ => false,
    }
}

/// Ends on Ctrl+C or a termination signal. It starts to listen now, not when it is first awaited.
#[cfg(unix)]
fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    })
}

#[cfg(not(unix))]
fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}
