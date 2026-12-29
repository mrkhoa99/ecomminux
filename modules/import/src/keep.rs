//! Removes old imports, and finds those that nobody works on any more.

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::{Job, StartNow, Work};
use serde::{Deserialize, Serialize};

use crate::api::KEEP_IMPORTS;
use crate::end::{Ending, end};
use crate::start::start_next;

pub(crate) const EVERY: Duration = Duration::from_secs(60);

/// Longer than all pauses of a job together. Its next attempt would otherwise come too early.
const QUIET: Duration = Duration::from_secs(3 * 60 * 60);

/// Each can have 10,000 refused lines.
const REMOVE_AT_ONCE: i64 = 20;

const LOOK: Caller = Caller::system("import");

#[derive(Serialize, Deserialize)]
pub(crate) struct RemoveOld;

impl Job for RemoveOld {
    const NAME: &'static str = "import.remove_old";
    const LIMIT: Duration = Duration::from_secs(60 * 60);

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        while database.execute(&work.caller(), &RemoveSome).await? > 0 {}
        Ok(())
    }
}

struct RemoveSome;

impl Command for RemoveSome {
    const NAME: &'static str = "import.remove_some";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    const LIMIT: Duration = Duration::from_secs(60);
    type Output = u64;

    async fn run(&self, tx: &mut Tx) -> Result<u64, CommandError> {
        tx.nothing_to_record();
        let remove = sqlx::query(
            "DELETE FROM import.import WHERE id IN (
                 SELECT id FROM import.import WHERE ended_at < now() - make_interval(secs => $1)
                 ORDER BY ended_at LIMIT $2)",
        );
        let remove = remove.bind(KEEP_IMPORTS.as_secs_f64()).bind(REMOVE_AT_ONCE);
        Ok(remove.execute(tx.db()).await?.rows_affected())
    }
}

/// A program that ends during the last attempt of a job cannot say so. The import would then block all others of its kind.
pub(crate) async fn look(database: Database) -> Result<(), CommandError> {
    let sql = "SELECT id FROM import.import WHERE state IN ('fetching', 'running')
             AND moved_at < now() - make_interval(secs => $1)";
    let quiet = sqlx::query_scalar(sql).bind(QUIET.as_secs_f64());
    let quiet: Vec<i64> = quiet.fetch_all(database.read()).await?;
    for import in quiet {
        database.execute(&LOOK, &EndIfLost { import }).await?;
    }
    let sql = "SELECT DISTINCT load FROM import.import WHERE state = 'waiting' ORDER BY load";
    let waiting: Vec<String> = sqlx::query_scalar(sql).fetch_all(database.read()).await?;
    for load in waiting {
        database.execute(&LOOK, &StartNext { load }).await?;
    }
    Ok(())
}

struct EndIfLost {
    import: i64,
}

impl Command for EndIfLost {
    const NAME: &'static str = "import.end_if_lost";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let sql = "SELECT job FROM import.import WHERE id = $1 AND state IN ('fetching', 'running') FOR UPDATE";
        let find = sqlx::query_scalar(sql).bind(self.import);
        let Some(job): Option<Option<i64>> = find.fetch_optional(tx.db()).await? else {
            return Ok(());
        };
        let state = match job {
            Some(job) => tx.start_job_now(job).await?,
            None => StartNow::Ended,
        };
        if state == StartNow::Ended {
            let ending = Ending::failed("lost", "the program ended several times during the work");
            end(tx, self.import, &ending).await?;
        }
        Ok(())
    }
}

/// Usually the one before does this at its end.
struct StartNext {
    load: String,
}

impl Command for StartNext {
    const NAME: &'static str = "import.start_next";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        start_next(tx, &self.load).await
    }
}
