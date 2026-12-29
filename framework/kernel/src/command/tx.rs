use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};

use super::{Command, CommandError, Database, Problems};
use crate::access::{Access, Caller, Guards, Permission, check};
use crate::api::LoadKind;
use crate::encryption::Encryption;
use crate::hook::Hooks;
use crate::record::{Ended, Recorder};
use crate::service::Services;

/// The open transaction of a command. Only [`Database::execute`](super::Database::execute) can make
/// one, and only it can save.
pub struct Tx {
    caller: Caller,
    transaction: Transaction<'static, Postgres>,
    hooks: Arc<Hooks>,
    services: Arc<Services>,
    encryption: Arc<Encryption>,
    job_kinds: Arc<[&'static str]>,
    loads: Arc<[LoadKind]>,
    guards: Guards,
    /// The staff member that the command is done for.
    staff: Option<i64>,
    /// A nested command or a place has failed, so nothing can be saved.
    failed: bool,
    entries: Vec<Entry>,
    /// The tags of answers that are not right any more.
    clears: Vec<String>,
    /// The result for the recorder.
    result: &'static str,
    /// The command that runs now has said what it changed.
    stated: bool,
}

struct Entry {
    kind: &'static str,
    record_id: i64,
    action: &'static str,
}

/// A change that a command would save, see [`Database::dry_run`](super::Database::dry_run).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlannedChange {
    /// Such as `catalog.product`.
    pub kind: &'static str,
    pub record_id: i64,
    /// Such as `edited`.
    pub action: &'static str,
}

impl Tx {
    pub(super) fn new(
        caller: Caller,
        transaction: Transaction<'static, Postgres>,
        hooks: Arc<Hooks>,
        database: &Database,
    ) -> Self {
        Self {
            caller,
            transaction,
            hooks,
            services: Arc::clone(&database.services),
            encryption: Arc::clone(&database.encryption),
            job_kinds: Arc::clone(&database.job_kinds),
            loads: Arc::clone(&database.loads),
            guards: database.guards.clone(),
            staff: None,
            failed: false,
            entries: Vec::new(),
            clears: Vec::new(),
            result: "saved",
            stated: false,
        }
    }

    /// Who the request comes from. Use it for questions such as "is this order yours?".
    pub fn caller(&self) -> &Caller {
        &self.caller
    }

    /// Must be the first step of every command. It also limits the time of the transaction.
    pub(crate) async fn check_caller(
        &mut self,
        access: Access,
        what: &str,
        limit: Duration,
    ) -> Result<(), CommandError> {
        let db = &mut self.transaction;
        self.staff = check(db, &self.guards, &self.caller, access, what, limit).await?;
        Ok(())
    }

    /// Checks one more permission, for a command that needs different ones for different inputs.
    pub async fn check_permission(
        &mut self,
        permission: &'static Permission,
    ) -> Result<(), CommandError> {
        let access = Access::Needs(permission);
        let (db, limit) = (&mut self.transaction, Duration::from_secs(5));
        check(db, &self.guards, &self.caller, access, "a check", limit).await?;
        Ok(())
    }

    /// The connection, for sqlx queries. Do not run `COMMIT` or `ROLLBACK` on it.
    pub fn db(&mut self) -> &mut PgConnection {
        &mut self.transaction
    }

    /// The hooks of the project, for [`AdjustPlace::run`](crate::hook::AdjustPlace::run).
    pub fn hooks(&self) -> &Hooks {
        &self.hooks
    }

    /// Everything that can be loaded from a file in this project.
    pub fn loads(&self) -> &[LoadKind] {
        &self.loads
    }

    /// The services of the project, for [`Service::get`](crate::service::Service::get).
    pub fn services(&self) -> &Services {
        &self.services
    }

    /// Encrypts what nobody may read in the database.
    pub fn encryption(&self) -> &Encryption {
        &self.encryption
    }

    /// The names of all kinds of jobs in the project.
    pub(crate) fn job_kinds(&self) -> &[&'static str] {
        &self.job_kinds
    }

    pub(crate) fn shared_hooks(&self) -> Arc<Hooks> {
        Arc::clone(&self.hooks)
    }

    /// Returns the value before.
    pub(crate) fn set_failed(&mut self, failed: bool) -> bool {
        std::mem::replace(&mut self.failed, failed)
    }

    pub(crate) fn parts(&mut self) -> (&Caller, &mut PgConnection) {
        (&self.caller, &mut self.transaction)
    }

    /// Adds a change to the change log. It is saved together with the command. `kind` is
    /// `<module>.<record>`, such as `catalog.product`, and `action` is a word such as `edited`.
    ///
    /// The command must hold the lock of this record, or readers can receive changes in the wrong
    /// order. Editing the record's own row locks it. If you edit only a part of the record, such as a
    /// price, lock the record first with `FOR UPDATE`.
    pub fn record(&mut self, kind: &'static str, record_id: i64, action: &'static str) {
        self.stated = true;
        self.entries.push(Entry {
            kind,
            record_id,
            action,
        });
    }

    /// Removes every kept answer with this tag, on every copy of the program and within one second after the
    /// command is saved. See [`Database::cached`](super::Database::cached).
    pub fn clear(&mut self, tag: impl Into<String>) {
        self.clears.push(tag.into());
    }

    /// Says that readers of the change log do not need to know about this command. A command that
    /// calls neither this nor [`record`](Self::record) fails.
    pub fn nothing_to_record(&mut self) {
        self.stated = true;
    }

    /// The command gave a saved answer again, and changed nothing.
    pub(super) fn repeated(&mut self) {
        self.stated = true;
        self.result = "repeated";
    }

    /// Runs another command as part of this change. If it fails, nothing of the whole change can be
    /// saved, even if the error is ignored, because it may have stopped halfway.
    pub async fn run<C: Command>(&mut self, command: &C) -> Result<C::Output, CommandError> {
        let failed_before = self.failed;
        // Set first, so it is also true when this future is dropped halfway.
        self.failed = true;
        let mut problems = Problems::default();
        command.validate(&mut problems);
        problems.into_result()?;
        self.stated = false;
        let output = command.run(self).await?;
        self.check_stated(C::NAME)?;
        self.failed = failed_before;
        Ok(output)
    }

    /// A forgotten entry would leave search and cache out of date, and nobody would notice.
    fn check_stated(&self, command: &str) -> Result<(), CommandError> {
        if self.stated {
            return Ok(());
        }
        Err(CommandError::internal(format!(
            "the command {command} did not call `record` or `nothing_to_record`"
        )))
    }

    /// Finds errors that the command ignored, writes the change log, and tells the recorder. The log
    /// comes after the work of the command, which then holds all of its locks, so its IDs follow the order of the changes
    /// to a record. Returns the ID of the recorder's entry, if there is one.
    pub(super) async fn check(
        &mut self,
        command: &str,
        recorder: Option<&dyn Recorder>,
    ) -> Result<Option<i64>, CommandError> {
        if self.failed {
            return Err(CommandError::internal(
                "the command ignored a failed nested command or a failed place",
            ));
        }
        self.check_stated(command)?;
        let changes = self.planned();
        self.write_entries().await?;
        let entry = match recorder {
            Some(recorder) => {
                let ended = Ended {
                    command,
                    caller: &self.caller,
                    staff: self.staff,
                    result: self.result,
                    missing: None,
                    changes: &changes,
                };
                recorder.saved(&mut self.transaction, ended).await?
            }
            None => None,
        };
        // After an ignored database error, `COMMIT` saves nothing and still reports success. This
        // statement fails then. It also runs delayed constraint checks while errors are still clear.
        sqlx::raw_sql("SET CONSTRAINTS ALL IMMEDIATE")
            .execute(self.db())
            .await?;
        Ok(entry)
    }

    /// One statement for both, so that the clears cost no extra trip to the database.
    async fn write_entries(&mut self) -> Result<(), sqlx::Error> {
        let entries = std::mem::take(&mut self.entries);
        let kinds: Vec<_> = entries.iter().map(|entry| entry.kind).collect();
        let records: Vec<_> = entries.iter().map(|entry| entry.record_id).collect();
        let actions: Vec<_> = entries.iter().map(|entry| entry.action).collect();
        let mut clears = std::mem::take(&mut self.clears);
        clears.sort_unstable();
        clears.dedup();
        sqlx::query(
            "WITH change AS (
                 INSERT INTO kernel.change (kind, record_id, action)
                 SELECT kind, record_id, action FROM unnest($1::text[], $2::bigint[], $3::text[])
                     WITH ORDINALITY AS entry (kind, record_id, action, position)
                 ORDER BY position
             )
             INSERT INTO kernel.cache_clear (tags) SELECT $4::text[] WHERE cardinality($4) > 0",
        )
        .bind(kinds)
        .bind(records)
        .bind(actions)
        .bind(clears)
        .execute(self.db())
        .await?;
        Ok(())
    }

    /// What the command has recorded until now.
    pub(super) fn planned(&self) -> Vec<PlannedChange> {
        let planned = |entry: &Entry| PlannedChange {
            kind: entry.kind,
            record_id: entry.record_id,
            action: entry.action,
        };
        self.entries.iter().map(planned).collect()
    }

    pub(super) async fn undo(self) -> Result<(), sqlx::Error> {
        self.transaction.rollback().await
    }

    pub(super) async fn commit(self) -> Result<(), sqlx::Error> {
        self.transaction.commit().await
    }
}
