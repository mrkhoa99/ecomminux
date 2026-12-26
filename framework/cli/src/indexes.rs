//! The commands for indexes.

use std::io::{self, Write};

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;

use crate::RunError;
use crate::config::IndexesCommand;

const INDEXES: Caller = Caller::system("indexes");

pub(crate) async fn run(command: &IndexesCommand, database: &Database) -> Result<(), RunError> {
    match command {
        IndexesCommand::List(_) => {
            let mut out = io::stdout().lock();
            for index in database.indexes().await? {
                let version = index
                    .version
                    .map_or("-".to_owned(), |version| version.to_string());
                write!(out, "{}  {}  version {version}", index.name, index.state)?;
                if let Some(written) = index.written {
                    write!(out, "  {written} records written")?;
                }
                if index.waiting > 0 {
                    write!(out, "  {} records wait", index.waiting)?;
                }
                writeln!(out)?;
            }
        }
        IndexesCommand::Rebuild(args) => {
            database.rebuild_index(&INDEXES, &args.name).await?;
            println!("a worker will build it again");
        }
    }
    Ok(())
}
