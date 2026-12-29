//! Starts the saved imports of every night.

use ecomminux_kernel::access::{Access, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Tx};
use ecomminux_kernel::job::{Job, Work};
use serde::{Deserialize, Serialize};

use crate::api::IMPORT;
use crate::start::start_next;

#[derive(Serialize, Deserialize)]
pub(crate) struct Nightly;

impl Job for Nightly {
    const NAME: &'static str = "import.nightly";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        // Together with the end of the job, so that a repeated one does not start them again.
        work.finish_with(&StartAll).await
    }
}

struct StartAll;

impl Command for StartAll {
    const NAME: &'static str = "import.start_nightly";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        // One that still runs from the last night does not start again.
        let sql = "INSERT INTO import.import (saved, load, fields, caller, address)
             SELECT id, load, fields, caller, address FROM import.saved WHERE nightly ORDER BY id
             ON CONFLICT DO NOTHING RETURNING id, load";
        let started: Vec<(i64, String)> = sqlx::query_as(sql).fetch_all(tx.db()).await?;
        let mut loads = Vec::new();
        for (import, load) in started {
            tx.record(IMPORT, import, "started");
            loads.push(load);
        }
        // Always in the same order, so that two transactions never wait for each other.
        loads.sort_unstable();
        loads.dedup();
        for load in loads {
            start_next(tx, &load).await?;
        }
        Ok(())
    }
}
