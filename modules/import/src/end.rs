//! The end of an import, in every way.

use ecomminux_kernel::access::{Access, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Tx};

use crate::api::{FILE, IMPORT};
use crate::start::start_next;

#[derive(Clone, Debug)]
pub(crate) enum Ending {
    Done,
    Cancelled,
    Failed { code: String, reason: String },
}

impl Ending {
    pub(crate) fn failed(code: &str, reason: impl Into<String>) -> Self {
        Self::Failed {
            code: code.to_owned(),
            reason: reason.into(),
        }
    }

    pub(crate) fn because(error: &CommandError) -> Self {
        Self::failed(error.kind(), error.to_string())
    }
}

/// Ends it and starts the next one. Nothing happens if it has ended already.
pub(crate) async fn end(tx: &mut Tx, import: i64, ending: &Ending) -> Result<(), CommandError> {
    let (state, code, reason) = match ending {
        Ending::Done => ("done", None, None),
        Ending::Cancelled => ("cancelled", None, None),
        Ending::Failed { code, reason } => ("failed", Some(code), Some(reason)),
    };
    // A CTE sees the row as it was before.
    let sql = sqlx::query_as(
        "WITH before AS (SELECT id, file, load FROM import.import WHERE id = $1 AND ended_at IS NULL FOR UPDATE)
         UPDATE import.import i SET state = $2, code = $3, reason = $4, ended_at = clock_timestamp(),
             percent = CASE WHEN $2 = 'done' THEN 100 ELSE percent END, file = NULL, address = NULL, job = NULL
         FROM before WHERE i.id = before.id RETURNING before.file, before.load",
    );
    let sql = sql.bind(import).bind(state).bind(code).bind(reason);
    let ended: Option<(Option<i64>, String)> = sql.fetch_optional(tx.db()).await?;
    let Some((file, load)) = ended else {
        tx.nothing_to_record();
        return Ok(());
    };
    let sql = "DELETE FROM import.fresh WHERE import = $1";
    sqlx::query(sql).bind(import).execute(tx.db()).await?;
    if let Some(file) = file {
        // The clean-up of the night removes it a day later.
        tx.release_file(&FILE, file).await?;
    }
    tx.record(IMPORT, import, state);
    start_next(tx, &load).await
}

pub(crate) struct End {
    pub(crate) import: i64,
    pub(crate) ending: Ending,
}

impl Command for End {
    const NAME: &'static str = "import.end";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        end(tx, self.import, &self.ending).await
    }
}
