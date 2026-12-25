use std::net::SocketAddr;
use std::str::FromStr;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use sqlx::postgres::PgConnectOptions;

#[derive(Parser)]
#[command(version, about = "Runs an ecomminux project")]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Set up storage, then answer requests, do background work, or both
    Run(RunArgs),
    /// Set up storage, create a staff member who may do everything, and print the ID
    AddOwner(AddOwnerArgs),
}

#[derive(Args)]
pub(crate) struct RunArgs {
    /// What this copy does
    #[arg(long, env = "ECOMMINUX_ROLE", value_enum, default_value_t = Role::All)]
    pub(crate) role: Role,

    #[command(flatten)]
    pub(crate) database: DatabaseArgs,

    /// Public address, for the roles "server" and "all"
    #[arg(long, env = "ECOMMINUX_LISTEN", default_value = "127.0.0.1:4000")]
    pub(crate) listen: SocketAddr,

    /// Operator address, for health and status. Do not make it public
    #[arg(long, env = "ECOMMINUX_OPS_LISTEN", default_value = "127.0.0.1:4001")]
    pub(crate) ops_listen: SocketAddr,
}

#[derive(Args)]
pub(crate) struct AddOwnerArgs {
    /// The name that other staff see
    #[arg(long)]
    pub(crate) name: String,

    #[command(flatten)]
    pub(crate) database: DatabaseArgs,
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
}
