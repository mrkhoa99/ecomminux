use std::sync::Arc;

use serde::Serialize;
use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};

use super::{Command, CommandError, Problems};
use crate::access::Caller;
use crate::encryption::Encryption;
use crate::hook::Hooks;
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
    /// A nested command or a place has failed, so nothing can be saved.
    failed: bool,
    entries: Vec<Entry>,
    /// The tags of answers that are not right any more.
    clears: Vec<String>,
    /// The result for the audit record.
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
        services: Arc<Services>,
        encryption: Arc<Encryption>,
        job_kinds: Arc<[&'static str]>,
    ) -> Self {
        Self {
            caller,
            transaction,
            hooks,
            services,
            encryption,
            job_kinds,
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

    /// The connection, for sqlx queries. Do not run `COMMIT` or `ROLLBACK` on it.
    pub fn db(&mut self) -> &mut PgConnection {
        &mut self.transaction
    }

    /// The hooks of the project, for [`AdjustPlace::run`](crate::hook::AdjustPlace::run).
    pub fn hooks(&self) -> &Hooks {
        &self.hooks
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

    /// Finds errors that the command ignored, and writes the change log and the audit entry. The log
    /// comes last, when the command holds all of its locks, so its IDs follow the order of the changes
    /// to a record. Returns the ID of the audit entry, if there is one.
    pub(super) async fn check(&mut self, command: &str) -> Result<Option<i64>, CommandError> {
        if self.failed {
            return Err(CommandError::internal(
                "the command ignored a failed nested command or a failed place",
            ));
        }
        self.check_stated(command)?;
        let audit = self.write_entries(command).await?;
        // After an ignored database error, `COMMIT` saves nothing and still reports success. This
        // statement fails then. It also runs delayed constraint checks while errors are still clear.
        sqlx::raw_sql("SET CONSTRAINTS ALL IMMEDIATE")
            .execute(self.db())
            .await?;
        Ok(audit)
    }

    /// One statement for everything, so that the audit record and the clears cost no extra trip to the
    /// database.
    ///
    /// Shoppers have no entry. They send most of the commands of a shop, and nobody asks who has put something into
    /// their cart. The change log has their changes as those of everybody else.
    async fn write_entries(&mut self, command: &str) -> Result<Option<i64>, sqlx::Error> {
        let entries = std::mem::take(&mut self.entries);
        let kinds: Vec<_> = entries.iter().map(|entry| entry.kind).collect();
        let records: Vec<_> = entries.iter().map(|entry| entry.record_id).collect();
        let actions: Vec<_> = entries.iter().map(|entry| entry.action).collect();
        let caller = self.caller.to_string();
        let caller_id = self.caller.id();
        let has_audit = !self.caller.is_shopper();
        let result = self.result;
        let mut clears = std::mem::take(&mut self.clears);
        clears.sort_unstable();
        clears.dedup();
        sqlx::query_scalar(
            "WITH entry AS (
                 SELECT * FROM unnest($1::text[], $2::bigint[], $3::text[])
                     WITH ORDINALITY AS entry (kind, record_id, action, position)
             ), change AS (
                 INSERT INTO kernel.change (kind, record_id, action)
                 SELECT kind, record_id, action FROM entry ORDER BY position
             ), clear AS (
                 INSERT INTO kernel.cache_clear (tags) SELECT $8::text[] WHERE cardinality($8) > 0
             ), audit AS (
                 INSERT INTO kernel.audit (command, caller, staff_id, result, changes)
                 SELECT $4, $5,
                     (SELECT CASE kind WHEN 'staff' THEN id ELSE works_for END
                      FROM kernel.caller WHERE id = $6), $7, (SELECT count(*) FROM entry)
                 WHERE $9
                 RETURNING id
             ), audit_change AS (
                 INSERT INTO kernel.audit_change (audit_id, position, kind, record_id, action)
                 SELECT audit.id, position, kind, record_id, action FROM audit, entry
             )
             SELECT id FROM audit",
        )
        .bind(kinds)
        .bind(records)
        .bind(actions)
        .bind(command)
        .bind(caller)
        .bind(caller_id)
        .bind(result)
        .bind(clears)
        .bind(has_audit)
        .fetch_optional(self.db())
        .await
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
