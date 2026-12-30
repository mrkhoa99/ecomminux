use std::net::SocketAddr;
use std::str::FromStr;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum, value_parser};
use ecomminux_files::{InvalidStorage, Storage};
use ecomminux_http::{InvalidNetwork, Network};
use serde::Serialize;
use sqlx::postgres::PgConnectOptions;

use crate::log::LogFormat;
use crate::log_backup::Limits;
use crate::log_file::Names;

#[derive(Parser)]
#[command(version, about = "Runs an ecomminux project")]
pub(crate) struct Cli {
    /// How the log is written
    #[arg(
        long,
        global = true,
        env = "ECOMMINUX_LOG_FORMAT",
        value_enum,
        default_value_t
    )]
    pub(crate) log_format: LogFormat,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Set up storage, then answer requests, do background work, or both
    Run(RunArgs),
    /// Look after the files of the modules, such as images
    #[command(subcommand)]
    Files(FilesCommand),
    /// Look after the background jobs that were given up
    #[command(subcommand)]
    Jobs(JobsCommand),
    /// Look after the indexes of the modules
    #[command(subcommand)]
    Indexes(IndexesCommand),
    /// Print a new key for ECOMMINUX_ENCRYPTION_KEYS. Needs no database
    NewKey,
    /// Create a module that starts and passes its tests, in the project of this folder. Needs no database
    NewModule {
        /// Such as `gift_cards`. It is also the name of the folder, the crate and the tables
        name: String,
    },
    /// Show every place where a module can join in, and what runs there. Needs no database
    Hooks,
    /// Show every service that a module can replace, and which module does. Needs no database
    Services,
    /// Print the description of the API in the form of OpenAPI, for making a client. Needs no database
    Api {
        /// Only what a storefront can use, and nothing for staff
        #[arg(long)]
        public: bool,
    },
}

#[derive(Args)]
pub(crate) struct RunArgs {
    /// What this copy does
    #[arg(long, env = "ECOMMINUX_ROLE", value_enum, default_value_t = Role::All)]
    pub(crate) role: Role,

    #[command(flatten)]
    pub(crate) database: DatabaseArgs,

    #[command(flatten)]
    pub(crate) files: FilesArgs,

    /// How many megabytes of answers this copy may keep in memory, for the roles "server" and "all". With 0,
    /// it keeps none
    #[arg(long, env = "ECOMMINUX_CACHE_MB", default_value_t = 64)]
    pub(crate) cache_mb: u32,

    /// Machines that are not public, but from which jobs may fetch files: names or IP addresses, separated
    /// by commas. Everybody who may load products can then fetch from them
    #[arg(long, env = "ECOMMINUX_FETCH_FROM", value_delimiter = ',')]
    pub(crate) fetch_from: Vec<String>,

    /// How many requests one sender may do in a minute, for the roles "server" and "all". A sixth of them can come
    /// at once. With 0, there is no limit
    #[arg(long, env = "ECOMMINUX_REQUESTS_PER_MINUTE", default_value_t = 3000)]
    pub(crate) requests_per_minute: u32,

    /// How many requests of one sender this copy answers at the same time. The others wait. With 0, there is no
    /// limit
    #[arg(long, env = "ECOMMINUX_REQUESTS_AT_ONCE", default_value_t = 8)]
    pub(crate) requests_at_once: u32,

    /// Your machines in front of this program: IP addresses or networks such as 10.0.0.0/8, separated by commas.
    /// They say in X-Forwarded-For who sends a request
    #[arg(long, env = "ECOMMINUX_PROXIES", default_value = "127.0.0.1,::1", value_parser = proxies)]
    pub(crate) proxies: Proxies,

    #[command(flatten)]
    pub(crate) log: LogArgs,

    /// Public address, for the roles "server" and "all"
    #[arg(long, env = "ECOMMINUX_LISTEN", default_value = "127.0.0.1:4000")]
    pub(crate) listen: SocketAddr,

    /// Operator address, for health and status. Do not make it public
    #[arg(long, env = "ECOMMINUX_OPS_LISTEN", default_value = "127.0.0.1:4001")]
    pub(crate) ops_listen: SocketAddr,
}

#[derive(Args)]
pub(crate) struct LogArgs {
    /// The whole log goes to files too, one or more for each day: with /var/log/shop/shop.log, the first one of a day is
    /// /var/log/shop/shop.2026-12-30.log
    #[arg(long = "log-file", env = "ECOMMINUX_LOG_FILE")]
    file: Option<String>,

    /// The log of all scheduled jobs in files of its own, for the roles "worker" and "all", one or more for each month: with
    /// /var/log/shop/schedule.log, the first one of a month is /var/log/shop/schedule.2026-12.log. The usual log has these lines
    /// too
    #[arg(long = "schedule-log", env = "ECOMMINUX_SCHEDULE_LOG")]
    schedule: Option<String>,

    /// Where finished log files are copied, compressed: a folder, or s3://bucket/folder. Without it, no log file is
    /// ever removed
    #[arg(long = "log-backup", env = "ECOMMINUX_LOG_BACKUP")]
    backup: Option<String>,

    /// Only for S3 that is not Amazon's
    #[arg(long = "log-backup-endpoint", env = "ECOMMINUX_LOG_BACKUP_ENDPOINT")]
    backup_endpoint: Option<String>,

    /// How many days a log file stays here after its backup
    #[arg(long = "log-days", env = "ECOMMINUX_LOG_DAYS", default_value_t = 14, value_parser = value_parser!(u32).range(1..))]
    days: u32,

    /// How many megabytes all log files may have together. Then the oldest are removed that have a backup
    #[arg(long = "log-mb", env = "ECOMMINUX_LOG_MB", default_value_t = 1000, value_parser = value_parser!(u32).range(10..))]
    megabytes: u32,
}

/// Where the log goes besides the error output.
pub(crate) struct LogFiles {
    /// Of the shop. Logs of modules are next to them.
    pub(crate) shop: Option<Names>,
    /// Of the scheduled jobs.
    pub(crate) jobs: Option<Names>,
    pub(crate) limits: Limits,
    pub(crate) backup: Option<Storage>,
}

impl LogArgs {
    pub(crate) fn files(&self) -> Result<Option<LogFiles>, LogMistake> {
        // An empty variable is the same as none.
        let set = |text: &Option<String>| text.clone().filter(|text| !text.trim().is_empty());
        let backup = set(&self.backup);
        let (shop, jobs) = (set(&self.file), set(&self.schedule));
        if shop.is_none() && jobs.is_none() {
            return match backup {
                Some(_) => Err(LogMistake::NoFile),
                None => Ok(None),
            };
        }
        let shop = shop.map(|file| Names::new(file.as_ref()));
        let jobs = jobs.map(|file| Names::new(file.as_ref()).map(Names::by_month));
        let endpoint = set(&self.backup_endpoint);
        let backup = backup.map(|place| Storage::for_backups(&place, endpoint.as_deref()));
        Ok(Some(LogFiles {
            shop: shop.transpose().map_err(LogMistake::File)?,
            jobs: jobs.transpose().map_err(LogMistake::Jobs)?,
            limits: Limits {
                days: self.days,
                megabytes: self.megabytes,
            },
            backup: backup.transpose().map_err(LogMistake::Backup)?,
        }))
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum LogMistake {
    #[error(
        "ECOMMINUX_LOG_BACKUP needs ECOMMINUX_LOG_FILE or ECOMMINUX_SCHEDULE_LOG, or there is nothing to copy"
    )]
    NoFile,
    #[error("cannot write the log file (ECOMMINUX_LOG_FILE): {0}")]
    File(#[source] std::io::Error),
    #[error("cannot write the log of the scheduled jobs (ECOMMINUX_SCHEDULE_LOG): {0}")]
    Jobs(#[source] std::io::Error),
    #[error("the place for log files (ECOMMINUX_LOG_BACKUP) is wrong: {0}")]
    Backup(#[source] InvalidStorage),
}

#[derive(Clone)]
pub(crate) struct Proxies(pub(crate) Vec<Network>);

fn proxies(text: &str) -> Result<Proxies, InvalidNetwork> {
    let parts = text.split(',').map(str::trim);
    let parts = parts.filter(|part| !part.is_empty());
    parts.map(str::parse).collect::<Result<_, _>>().map(Proxies)
}

#[derive(Subcommand)]
pub(crate) enum IndexesCommand {
    /// Show every index, and how far it is
    List(DatabaseOnly),
    /// Build an index again. It can be read meanwhile
    Rebuild(RebuildArgs),
}

impl IndexesCommand {
    pub(crate) fn database(&self) -> &DatabaseArgs {
        match self {
            Self::List(args) => &args.database,
            Self::Rebuild(args) => &args.database,
        }
    }
}

#[derive(Args)]
pub(crate) struct RebuildArgs {
    #[command(flatten)]
    database: DatabaseArgs,

    /// Such as search.products
    pub(crate) name: String,
}

#[derive(Subcommand)]
pub(crate) enum JobsCommand {
    /// Show the jobs that were given up, and why. At most 1,000
    List(DatabaseOnly),
    /// Let one job or all of a kind run again, for example after a repair
    Retry(RetryArgs),
    /// Remove a job that is no longer needed
    Remove(RemoveArgs),
}

impl JobsCommand {
    pub(crate) fn database(&self) -> &DatabaseArgs {
        match self {
            Self::List(args) => &args.database,
            Self::Retry(args) => &args.database,
            Self::Remove(args) => &args.database,
        }
    }
}

#[derive(Args)]
pub(crate) struct DatabaseOnly {
    #[command(flatten)]
    database: DatabaseArgs,
}

#[derive(Args)]
pub(crate) struct RetryArgs {
    #[command(flatten)]
    database: DatabaseArgs,

    /// The first number in `jobs list`
    #[arg(required_unless_present = "kind")]
    pub(crate) id: Option<i64>,

    /// Such as catalog.make_sizes
    #[arg(long, conflicts_with = "id")]
    pub(crate) kind: Option<String>,
}

#[derive(Args)]
pub(crate) struct RemoveArgs {
    #[command(flatten)]
    database: DatabaseArgs,

    /// The first number in `jobs list`
    pub(crate) id: i64,
}

#[derive(Subcommand)]
pub(crate) enum FilesCommand {
    /// Remove the files that nothing has used for a day. Run it once a day
    Clean(FilesOnly),
    /// Read every file, and show the missing and damaged ones
    Check(FilesOnly),
    /// Copy the files that another storage does not have yet. The shop can run meanwhile
    Copy(CopyArgs),
}

impl FilesCommand {
    /// What all of them need.
    pub(crate) fn common(&self) -> &FilesOnly {
        match self {
            Self::Clean(args) | Self::Check(args) => args,
            Self::Copy(args) => &args.common,
        }
    }
}

#[derive(Args)]
pub(crate) struct FilesOnly {
    #[command(flatten)]
    pub(crate) database: DatabaseArgs,

    #[command(flatten)]
    pub(crate) files: FilesArgs,
}

#[derive(Args)]
pub(crate) struct CopyArgs {
    #[command(flatten)]
    pub(crate) common: FilesOnly,

    /// A folder, or s3://bucket/folder
    #[arg(long)]
    pub(crate) to: String,

    /// Only for S3 that is not Amazon's
    #[arg(long)]
    pub(crate) to_endpoint: Option<String>,
}

#[derive(Args)]
pub(crate) struct FilesArgs {
    /// Where the files are: a folder, or s3://bucket/folder. Needed if a module accepts files
    #[arg(long = "files", env = "ECOMMINUX_FILES")]
    pub(crate) address: Option<String>,

    /// Only for S3 that is not Amazon's, such as https://<account>.r2.cloudflarestorage.com
    #[arg(long = "files-endpoint", env = "ECOMMINUX_FILES_ENDPOINT")]
    pub(crate) endpoint: Option<String>,
}

impl FilesArgs {
    pub(crate) fn storage(&self) -> Result<Storage, FilesMistake> {
        // An empty variable is the same as none.
        let set = |text: &Option<String>| text.clone().filter(|text| !text.trim().is_empty());
        let address = set(&self.address).ok_or(FilesMistake::NotSet)?;
        Ok(Storage::new(&address, set(&self.endpoint).as_deref())?)
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum FilesMistake {
    /// There is no default on purpose. In a container, a default folder would be lost with the next
    /// version, and all images with it.
    #[error(
        "a module of this project accepts files, so ECOMMINUX_FILES must be set to a folder that is kept, \
         such as /var/lib/ecomminux/files, or to s3://bucket/folder"
    )]
    NotSet,
    #[error(transparent)]
    Invalid(#[from] InvalidStorage),
}

#[derive(Args)]
pub(crate) struct DatabaseArgs {
    /// PostgreSQL address. Prefer the environment, because other users can see flags
    // It holds a password: hide it in the help, and check it ourselves, because clap repeats a wrong
    // value in its message.
    #[arg(long, env = "DATABASE_URL", hide_env_values = true)]
    database_url: String,

    /// How many seconds to wait for the database at start
    #[arg(long, env = "ECOMMINUX_DATABASE_WAIT", default_value_t = 30)]
    database_wait: u64,
}

impl DatabaseArgs {
    /// The error has no details on purpose, because the address holds a password.
    pub(crate) fn options(&self) -> Result<PgConnectOptions, InvalidDatabaseUrl> {
        let url = &self.database_url;
        if !url.starts_with("postgres://") && !url.starts_with("postgresql://") {
            return Err(InvalidDatabaseUrl);
        }
        PgConnectOptions::from_str(url).map_err(|_| InvalidDatabaseUrl)
    }

    pub(crate) fn wait(&self) -> Duration {
        Duration::from_secs(self.database_wait)
    }
}

#[derive(Debug, thiserror::Error)]
#[error(
    "the database address (DATABASE_URL) is not valid. Expected postgres://user:password@host:port/name"
)]
pub(crate) struct InvalidDatabaseUrl;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    /// Answer requests
    Server,
    /// Do background work
    Worker,
    /// Both
    All,
}

impl Role {
    pub(crate) fn answers_requests(self) -> bool {
        self != Self::Worker
    }

    pub(crate) fn does_background_work(self) -> bool {
        self != Self::Server
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use super::*;

    /// The other tests switch the limits off, so nobody else would notice.
    #[test]
    fn a_sender_has_limits_without_a_setting() {
        let args = ["shop", "run", "--database-url", "postgres://localhost/shop"];
        let Command::Run(run) = Cli::try_parse_from(args).unwrap().command else {
            panic!("another command");
        };
        assert_eq!((run.requests_per_minute, run.requests_at_once), (3000, 8));
        let same_machine = ["127.0.0.1", "::1"].map(|address| address.parse().unwrap());
        assert_eq!(run.proxies.0, same_machine);
    }
}
