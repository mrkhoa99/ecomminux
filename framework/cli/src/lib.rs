//! Starts an ecomminux project. A project's `main` calls [`run`] with its list of modules.

mod config;
mod hooks;
mod indexes;
mod jobs;
mod log;
mod log_backup;
mod log_file;
mod new_module;
mod operator;
mod ops;
mod own_logs;
mod report;
mod services;

use std::future::Future;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use clap::{CommandFactory, FromArgMatches};
use ecomminux_files::{Files, Storage, StorageError};
use ecomminux_http::{Api, Audience, Limits};
use ecomminux_kernel::cache::Cache;
use ecomminux_kernel::command::{CommandError, Database, Problem};
use ecomminux_kernel::encryption::new_key;
use ecomminux_kernel::operator::{Given, OperatorCommand};
use ecomminux_kernel::{Module, Registry, SetupError, Status, set_up};
use ecomminux_worker::Worker;
use sqlx::postgres::{PgConnectOptions, PgConnection};
use sqlx::{ConnectOptions, Connection};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use config::{
    Cli, Command, DatabaseArgs, FilesArgs, FilesCommand, FilesMistake, IndexesCommand, JobsCommand,
    LogMistake, RunArgs,
};
use log::{LogFormat, Places};
use log_backup::Backup;
use log_file::{Complaints, LogFile, Names};
use ops::Ops;
use own_logs::OwnLogs;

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
    #[error("cannot use the file storage {name}: {source}")]
    Storage { name: String, source: StorageError },
    #[error(transparent)]
    Files(#[from] StorageError),
    #[error("{0} files are missing or damaged")]
    BadFiles(u64),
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

fn printed(result: io::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error, 1),
    }
}

/// Reads the settings, sets up the modules and runs until the process is told to stop.
pub fn run(modules: Vec<Box<dyn Module>>) -> ExitCode {
    let own = Cli::command();
    let added = match operator::collect(&modules, &own) {
        Ok(added) => added,
        Err(error) => return fail(&error, MISTAKE),
    };
    let all = own.subcommands(added.iter().map(operator::for_clap));
    let matches = all.get_matches();
    let format = matches.get_one::<LogFormat>("log_format");
    let format = format.copied().unwrap_or_default();
    if let Some((name, matches)) = matches.subcommand()
        && let Some(command) = added.iter().find(|command| command.name() == name)
    {
        let given = operator::given(command, matches);
        let database = DatabaseArgs::from_arg_matches(matches);
        let database = database.unwrap_or_else(|error| error.exit());
        return run_added(command, given, &database, modules, format);
    }
    let command = Cli::from_arg_matches(&matches);
    let command = command.unwrap_or_else(|error| error.exit()).command;
    // Before the registry, because that refuses wrong keys, and this is how to get a right one.
    if matches!(command, Command::NewKey) {
        return match new_key() {
            Ok(key) => printed(writeln!(io::stdout(), "{key}")),
            Err(error) => fail(&error, 1),
        };
    }
    if let Command::NewModule { name } = &command {
        return match new_module::create(name, &mut io::stdout()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail(&error, MISTAKE),
        };
    }
    let registry = match Registry::new(modules) {
        Ok(registry) => registry,
        Err(error) => return fail(&error, MISTAKE),
    };
    let database = match &command {
        Command::Run(args) => &args.database,
        Command::Files(command) => &command.common().database,
        Command::Jobs(command) => command.database(),
        Command::Indexes(command) => command.database(),
        // Done above.
        Command::NewKey | Command::NewModule { .. } => return ExitCode::SUCCESS,
        Command::Api { public } => {
            let audience = match public {
                true => Audience::Public,
                false => Audience::Everybody,
            };
            return match Api::new(&registry) {
                Ok(api) => printed(writeln!(io::stdout(), "{:#}", api.describe(audience))),
                Err(error) => fail(&error, MISTAKE),
            };
        }
        Command::Hooks => return printed(hooks::print(registry.hooks(), &mut io::stdout())),
        Command::Services => {
            return printed(services::print(registry.services(), &mut io::stdout()));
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

    let storages = match storages(&command, &registry) {
        Ok(storages) => storages,
        Err(error) => return fail(&error, MISTAKE),
    };

    let is_shop = matches!(command, Command::Run(_));
    let mut backup = None;
    let reports = if let Command::Run(args) = &command {
        let files = match args.log.files() {
            Ok(files) => files,
            Err(error) => return fail(&error, MISTAKE),
        };
        let mut places = Places::default();
        if let Some(files) = files {
            let complaints = Arc::new(Complaints::new(format));
            let megabytes = files.limits.megabytes;
            let open =
                |names: &Names| LogFile::new(names.clone(), megabytes, Arc::clone(&complaints));
            match files.shop.as_ref().map(open).transpose() {
                Ok(file) => places.all = file,
                Err(error) => return fail(&LogMistake::File(error), MISTAKE),
            }
            match files.jobs.as_ref().map(open).transpose() {
                Ok(file) => places.jobs = file,
                Err(error) => return fail(&LogMistake::Jobs(error), MISTAKE),
            }
            let own = |names: &Names| {
                Arc::new(OwnLogs::new(
                    names.clone(),
                    megabytes,
                    Arc::clone(&complaints),
                ))
            };
            places.own = files.shop.as_ref().map(own);
            backup = Some(Backup::new(files, places.own.clone()));
        }
        log::start_and_report(format, &registry, places)
    } else {
        log::start(format);
        None
    };

    let result = tokio::runtime::Runtime::new()
        .map_err(RunError::from)
        .and_then(|runtime| match command {
            Command::Run(args) => {
                let files = storages.0.map(|storage| Files::new(&registry, storage));
                if let Some(backup) = backup {
                    // It ends with the program.
                    runtime.spawn(backup.run());
                }
                runtime.block_on(start(args, registry, api, files, database))
            }
            Command::Files(command) => {
                runtime.block_on(look_after_files(command, registry, storages, database))
            }
            Command::Jobs(command) => {
                runtime.block_on(look_after_jobs(command, registry, database))
            }
            Command::Indexes(command) => {
                runtime.block_on(look_after_indexes(command, registry, database))
            }
            // Done above, without a database.
            Command::Api { .. }
            | Command::Hooks
            | Command::Services
            | Command::NewKey
            | Command::NewModule { .. } => Ok(()),
        });
    let code = match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if is_shop => {
            log::stopped(format, &error);
            ExitCode::FAILURE
        }
        Err(error) => fail(&error, 1),
    };
    if let Some(reports) = reports {
        reports.finish();
    }
    code
}

/// Runs a command that a module has added.
fn run_added(
    command: &OperatorCommand,
    given: Given,
    args: &DatabaseArgs,
    modules: Vec<Box<dyn Module>>,
    format: LogFormat,
) -> ExitCode {
    let registry = match Registry::new(modules) {
        Ok(registry) => registry,
        Err(error) => return fail(&error, MISTAKE),
    };
    let options = match args.options() {
        Ok(options) => options,
        Err(error) => return fail(&error, MISTAKE),
    };
    log::start(format);
    let work = async {
        wait_for_database(&options, args.wait()).await?;
        set_up(&registry, &options, &Status::new(&registry)).await?;
        let database = Database::new(options, &registry);
        Ok(command.run(database, given).await?)
    };
    let text = tokio::runtime::Runtime::new()
        .map_err(RunError::from)
        .and_then(|runtime| runtime.block_on(work));
    match text {
        Ok(text) => printed(write!(io::stdout(), "{text}")),
        Err(error) => fail(&error, 1),
    }
}

fn fail(error: &dyn std::error::Error, code: u8) -> ExitCode {
    eprintln!("error: {error}");
    ExitCode::from(code)
}

async fn look_after_jobs(
    command: JobsCommand,
    registry: Registry,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    wait_for_database(&database, command.database().wait()).await?;
    set_up(&registry, &database, &Status::new(&registry)).await?;
    jobs::run(&command, &Database::new(database, &registry)).await
}

async fn look_after_indexes(
    command: IndexesCommand,
    registry: Registry,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    wait_for_database(&database, command.database().wait()).await?;
    set_up(&registry, &database, &Status::new(&registry)).await?;
    indexes::run(&command, &Database::new(database, &registry)).await
}

/// The storage of the project, and the one to copy to.
type Storages = (Option<Storage>, Option<Storage>);

fn storages(command: &Command, registry: &Registry) -> Result<Storages, FilesMistake> {
    match command {
        // Without files, nobody needs to think about a storage.
        Command::Run(args) if !registry.file_kinds().is_empty() => {
            Ok((Some(args.files.storage()?), None))
        }
        Command::Files(command) => {
            let to = match command {
                FilesCommand::Copy(args) => {
                    let to = FilesArgs {
                        address: Some(args.to.clone()),
                        endpoint: args.to_endpoint.clone(),
                    };
                    Some(to.storage()?)
                }
                _ => None,
            };
            Ok((Some(command.common().files.storage()?), to))
        }
        _ => Ok((None, None)),
    }
}

async fn test(storage: &Storage) -> Result<(), RunError> {
    storage.test().await.map_err(|source| RunError::Storage {
        name: storage.name(),
        source,
    })
}

async fn look_after_files(
    command: FilesCommand,
    registry: Registry,
    (storage, to): Storages,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    let Some(storage) = storage else {
        return Ok(());
    };
    test(&storage).await?;
    if let Some(to) = &to {
        test(to).await?;
    }
    wait_for_database(&database, command.common().database.wait()).await?;
    set_up(&registry, &database, &Status::new(&registry)).await?;
    let database = Database::new(database, &registry);
    let files = Files::new(&registry, storage);
    let mut bad = 0;
    match (command, to) {
        (FilesCommand::Clean(_), _) => {
            println!("removed {}", files.clean(&database).await?);
        }
        (FilesCommand::Copy(_), Some(to)) => {
            let done = files.copy(&database, &to).await?;
            for problem in &done.problems {
                println!("{problem}");
            }
            println!("copied {}, already there {}", done.copied, done.skipped);
            bad = done.problems.len() as u64;
        }
        _ => {
            let show = |problem: &ecomminux_files::Problem| {
                bad += 1;
                println!("{problem}");
            };
            println!("checked {}", files.check(&database, show).await?);
        }
    }
    if bad > 0 {
        return Err(RunError::BadFiles(bad));
    }
    Ok(())
}

async fn start(
    args: RunArgs,
    registry: Registry,
    mut api: Api,
    files: Option<Files>,
    database: PgConnectOptions,
) -> Result<(), RunError> {
    let stop_signal = stop_signal()?;
    tokio::pin!(stop_signal);
    let (stop, stopped) = watch::channel(false);
    hooks::warn(registry.hooks());
    services::tell(registry.services());
    if registry.recorder().is_none() {
        tracing::warn!("no module keeps a record of who did what");
    }
    let mut servers = JoinSet::new();

    // Opened first, so an operator can see a start that is slow or waiting.
    let status = Status::new(&registry);
    let cache = (args.role.answers_requests() && args.cache_mb > 0)
        .then(|| Cache::new(usize::try_from(args.cache_mb).unwrap_or(usize::MAX) * 1_000_000));
    let limits = args.role.answers_requests().then(|| {
        let proxies = args.proxies.0.clone();
        Limits::new(args.requests_per_minute, args.requests_at_once, proxies)
    });
    let ops = ops::router(Ops {
        role: args.role,
        status: status.clone(),
        database: Database::new(database.clone(), &registry),
        cache: cache.clone(),
        limits: limits.clone(),
    });
    serve(&mut servers, "operator", args.ops_listen, ops, &stopped).await?;

    let set_up = async {
        wait_for_database(&database, args.database.wait()).await?;
        if let Some(files) = &files {
            test(files.storage()).await?;
        }
        set_up(&registry, &database, &status).await?;
        Ok::<_, RunError>(())
    };
    tokio::select! {
        result = set_up => result?,
        () = &mut stop_signal => return Ok(()),
    }

    if args.role.does_background_work() {
        // With its own connections, so that it never takes those of the requests.
        let mut worker = Worker::new(Database::new(database.clone(), &registry), &registry);
        if let Some(files) = &files {
            let files = files.clone().fetch_also_from(&args.fetch_from);
            worker = worker.with_files(Arc::new(files));
        }
        let stopped = stopped.clone();
        servers.spawn(async move {
            worker.run(stopped).await;
            Ok(())
        });
    }
    if args.role.answers_requests() {
        // Nobody waits longer for a read, so PostgreSQL must stop it too. Commands set their own limit.
        let database = database.options([("statement_timeout", "30s")]);
        if let Some(files) = files {
            api = api.with_files(files);
        }
        if let Some(limits) = limits {
            api = api.with_limits(limits);
        }
        let mut database = Database::new(database, &registry);
        if let Some(cache) = cache {
            database = database.with_cache(cache.clone());
            let database = database.clone();
            // It ends with the program.
            tokio::spawn(async move { cache.follow(&database).await });
        }
        let router = api.router(database);
        serve(&mut servers, "public", args.listen, router, &stopped).await?;
    }
    tracing::info!(role = ?args.role, "ready");

    stop_signal.await;
    tracing::info!("stopping");
    stop.send_replace(true);
    let all_stopped = async { while servers.join_next().await.is_some() {} };
    if timeout(STOP_WITHIN, all_stopped).await.is_err() {
        tracing::warn!("some requests or background work did not finish in time");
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
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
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
        tracing::warn!(error = last, "waiting for the database");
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
