//! The commands for jobs that were given up.

use std::io::{self, Write};

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::job::GivenUpJob;

use crate::RunError;
use crate::config::JobsCommand;

const JOBS: Caller = Caller::system("jobs");

/// More would not fit on a screen. After a repair, there are fewer.
const AT_MOST: u32 = 1000;

pub(crate) async fn run(command: &JobsCommand, database: &Database) -> Result<(), RunError> {
    match command {
        JobsCommand::List(_) => {
            let mut out = io::stdout().lock();
            for job in database.given_up_jobs(AT_MOST).await? {
                writeln!(out, "{}", line(&job))?;
            }
        }
        JobsCommand::Retry(args) => {
            let count = match (args.id, &args.kind) {
                (Some(id), _) => database.retry_job(&JOBS, id).await.map(|()| 1)?,
                (None, Some(kind)) => database.retry_jobs(&JOBS, kind).await?,
                // clap does not allow it.
                (None, None) => return Err(CommandError::NotFound("job").into()),
            };
            println!("{count} waiting again");
        }
        JobsCommand::Remove(args) => {
            database.remove_job(&JOBS, args.id).await?;
            println!("removed");
        }
    }
    Ok(())
}

/// One line for a person or a script. The parts have two spaces between them.
fn line(job: &GivenUpJob) -> String {
    let time = humantime::format_rfc3339_seconds(job.added_at);
    let GivenUpJob {
        id,
        kind,
        attempts,
        reason,
        ..
    } = job;
    let line = format!("{id}  {time}  {kind}  {attempts} attempts  {reason}");
    line.replace(char::is_control, "?")
}
