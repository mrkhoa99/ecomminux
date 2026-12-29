//! Fetches the file of an import from its address.

use std::time::Duration;

use ecomminux_kernel::access::{Access, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Temporary, Tx};
use ecomminux_kernel::file::Fetched;
use ecomminux_kernel::job::{Job, Work};
use serde::{Deserialize, Serialize};

use crate::api::FILE;
use crate::end::{End, Ending};
use crate::input::decrypt;
use crate::run::Load;
use crate::start::save_job;

#[derive(Serialize, Deserialize)]
pub(crate) struct Fetch {
    pub(crate) import: i64,
}

impl Job for Fetch {
    const NAME: &'static str = "import.fetch";
    /// A file can have 1 GB, and the other server can be slow.
    const LIMIT: Duration = Duration::from_secs(45 * 60);
    /// The last one is about 5 minutes after the first, because other imports may wait.
    const ATTEMPTS: u32 = 6;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let import = self.import;
        let sql = "SELECT cancel, address FROM import.import WHERE id = $1 AND state = 'fetching'";
        let find = sqlx::query_as(sql).bind(import);
        let found: Option<(bool, Option<Vec<u8>>)> =
            find.fetch_optional(work.database().read()).await?;
        let Some((cancel, address)) = found else {
            return Ok(());
        };
        if cancel {
            let ending = Ending::Cancelled;
            return work.finish_with(&End { import, ending }).await;
        }
        let address = address.ok_or_else(|| CommandError::internal("an import has no address"));
        let address = address.and_then(|address| decrypt(work.database(), &address));
        let fetched = match address {
            Ok(address) => work.fetch_file(&FILE, &address).await,
            Err(error) => Err(error),
        };
        let ending = match fetched {
            Ok(Fetched::File(file)) => return work.finish_with(&HasFile { import, file }).await,
            Ok(Fetched::Failed(failure)) if failure.can_pass && !work.is_last_attempt() => {
                return Err(CommandError::Temporary(Temporary::Outside));
            }
            Ok(Fetched::Failed(failure)) => Ending::failed(failure.code, failure.message),
            Err(error) if work.is_last_attempt() => Ending::because(&error),
            Err(error) => return Err(error),
        };
        work.finish_with(&End { import, ending }).await
    }
}

struct HasFile {
    import: i64,
    file: i64,
}

impl Command for HasFile {
    const NAME: &'static str = "import.has_file";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let sql = "UPDATE import.import SET file = $2, address = NULL, state = 'running', moved_at = clock_timestamp()
             WHERE id = $1 AND state = 'fetching'";
        let done = sqlx::query(sql).bind(self.import).bind(self.file);
        if done.execute(tx.db()).await?.rows_affected() == 0 {
            return Ok(());
        }
        tx.use_file(&FILE, "file", self.file).await?;
        let import = self.import;
        let job = tx.add_job(&Load { import }).await?;
        save_job(tx, import, job).await
    }
}
