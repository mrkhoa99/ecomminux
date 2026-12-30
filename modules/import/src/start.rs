//! Starts and cancels imports. One of a kind runs at a time, and the others wait in the table.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::job::StartNow;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, FILE, IMPORT};
use crate::end::{Ending, end};
use crate::fetch::Fetch;
use crate::input::{Fields, as_json, caller_for_later, check_address, check_load, encrypt};
use crate::run::Load;

/// Loads a file in the background. Give `file` or `address`.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct StartImport {
    /// The name of the command that runs for each line, such as `catalog.load_product`.
    pub load: String,
    /// What the address of this load has, such as `{"source": "erp"}`.
    pub fields: Option<Fields>,
    /// The ID of a file that the same caller has sent.
    pub file: Option<i64>,
    /// Where a worker can fetch the file.
    pub address: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartedImport {
    pub id: i64,
}

impl Command for StartImport {
    const NAME: &'static str = "import.start";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = StartedImport;

    fn validate(&self, problems: &mut Problems) {
        let one = self.file.is_some() != self.address.is_some();
        let message = "Give a file or an address, and not both";
        problems.check(one, "file", "invalid", message);
        if let Some(address) = &self.address {
            check_address(address, problems);
        }
    }

    async fn run(&self, tx: &mut Tx) -> Result<StartedImport, CommandError> {
        let fields = self.fields.clone().unwrap_or_default();
        check_load(tx, &self.load, &fields).await?;
        let caller = caller_for_later(tx)?;
        if let Some(file) = self.file {
            tx.use_file(&FILE, "file", file).await?;
        }
        let address = self.address.as_deref();
        let address = address.map(|address| encrypt(tx, address)).transpose()?;
        let add = sqlx::query_scalar(
            "INSERT INTO import.import (load, fields, caller, file, address) VALUES ($1, $2, $3, $4, $5) RETURNING id",
        );
        let add = add.bind(&self.load).bind(as_json(&fields));
        let add = add.bind(caller).bind(self.file).bind(address);
        let id = add.fetch_one(tx.db()).await?;
        tx.record(IMPORT, id, "started");
        start_next(tx, &self.load).await?;
        Ok(StartedImport { id })
    }
}

/// Lets the oldest one that waits begin, if none of this kind is active.
pub(crate) async fn start_next(tx: &mut Tx, load: &str) -> Result<(), CommandError> {
    // Two that end or start at the same moment would otherwise not see each other.
    let lock = "SELECT pg_advisory_xact_lock(hashtextextended('import ' || $1, 0))";
    sqlx::query(lock).bind(load).execute(tx.db()).await?;
    // One that is being cancelled at this moment is not waited for.
    let start = sqlx::query_as(
        "UPDATE import.import SET state = CASE WHEN file IS NULL THEN 'fetching' ELSE 'running' END,
             began_at = clock_timestamp(), moved_at = clock_timestamp()
         WHERE id = (SELECT id FROM import.import WHERE load = $1 AND state = 'waiting'
                 ORDER BY id LIMIT 1 FOR UPDATE SKIP LOCKED)
             AND NOT EXISTS (SELECT FROM import.import WHERE load = $1 AND state IN ('fetching', 'running'))
         RETURNING id, state",
    );
    let started: Option<(i64, String)> = start.bind(load).fetch_optional(tx.db()).await?;
    let Some((import, state)) = started else {
        return Ok(());
    };
    let job = match state.as_str() {
        "fetching" => tx.add_job(&Fetch { import }).await?,
        _ => tx.add_job(&Load { import }).await?,
    };
    save_job(tx, import, job).await
}

pub(crate) async fn save_job(tx: &mut Tx, import: i64, job: i64) -> Result<(), CommandError> {
    let sql = "UPDATE import.import SET job = $2 WHERE id = $1";
    let save = sqlx::query(sql).bind(import).bind(job);
    save.execute(tx.db()).await?;
    Ok(())
}

/// Stops an import soon. The lines that are done stay.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CancelImport {
    pub id: i64,
}

impl Command for CancelImport {
    const NAME: &'static str = "import.cancel";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let find = "SELECT state, job FROM import.import WHERE id = $1 FOR UPDATE";
        let find = sqlx::query_as(find).bind(self.id);
        let found: Option<(String, Option<i64>)> = find.fetch_optional(tx.db()).await?;
        let (state, job) = found.ok_or(CommandError::NotFound("import"))?;
        match state.as_str() {
            "waiting" => return end(tx, self.id, &Ending::Cancelled).await,
            "fetching" | "running" => {}
            _ => return Err(CommandError::Conflict("the import has ended")),
        }
        let sql = "UPDATE import.import SET cancel = true WHERE id = $1";
        sqlx::query(sql).bind(self.id).execute(tx.db()).await?;
        // The job may wait after a failure. Then it is not worth waiting for.
        let state = match job {
            Some(job) => tx.start_job_now(job).await?,
            None => StartNow::Ended,
        };
        if state == StartNow::Ended {
            return end(tx, self.id, &Ending::Cancelled).await;
        }
        tx.record(IMPORT, self.id, "cancelled");
        Ok(())
    }
}
