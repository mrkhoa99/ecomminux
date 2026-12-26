//! What operators see of indexes, and what they can do.

use serde::Serialize;

use crate::access::{Access, Caller, MAINTAIN};
use crate::command::{Command, CommandError, Database, Tx};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IndexStatus {
    pub name: String,
    /// `waiting`, `building`, `rebuilding` or `ready`. Only the last two can be read.
    pub state: String,
    /// The one that is read.
    pub version: Option<i32>,
    /// How many records the rebuild has written.
    pub written: Option<i64>,
    /// Since the rebuild began.
    pub building_seconds: Option<i64>,
    /// How many records are still to write after a change that concerns many.
    pub waiting: i64,
}

impl Database {
    /// The indexes of all modules.
    pub async fn indexes(&self) -> Result<Vec<IndexStatus>, CommandError> {
        type Row = (String, String, Option<i32>, Option<i64>, Option<i64>, i64);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT name, CASE WHEN building IS NULL AND slot IS NULL THEN 'waiting'
                     WHEN slot IS NULL THEN 'building' WHEN building IS NULL THEN 'ready'
                     ELSE 'rebuilding' END,
                 version, CASE WHEN building IS NOT NULL THEN written END,
                 extract(epoch FROM clock_timestamp() - began_at)::bigint,
                 (SELECT count(*) FROM kernel.index_record r WHERE r.name = name.name)
             FROM unnest($1::text[]) AS name LEFT JOIN kernel.index_state USING (name) ORDER BY name",
        )
        .bind(self.index_names())
        .fetch_all(self.read())
        .await?;
        let status = |(name, state, version, written, building_seconds, waiting)| IndexStatus {
            name,
            state,
            version,
            written,
            building_seconds,
            waiting,
        };
        Ok(rows.into_iter().map(status).collect())
    }

    /// Lets the worker build an index again. If it is being built now, another time follows.
    pub async fn rebuild_index(&self, caller: &Caller, name: &str) -> Result<(), CommandError> {
        if !self.index_names().contains(&name) {
            return Err(CommandError::NotFound("index"));
        }
        self.execute(caller, &Want { name }).await
    }
}

pub(super) struct Want<'a> {
    pub(super) name: &'a str,
}

impl Command for Want<'_> {
    const NAME: &'static str = "kernel.rebuild_index";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        sqlx::query(
            "INSERT INTO kernel.index_state (name, wanted) VALUES ($1, true)
             ON CONFLICT (name) DO UPDATE SET wanted = true",
        )
        .bind(self.name)
        .execute(tx.db())
        .await?;
        Ok(())
    }
}
