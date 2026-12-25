use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};

use super::{Command, CommandError, Problems};
use crate::access::Caller;

/// The open transaction of a command. Only [`Database::execute`](super::Database::execute) can make
/// one, and only it can save.
pub struct Tx {
    caller: Caller,
    transaction: Transaction<'static, Postgres>,
    failed: bool,
    entries: Vec<Entry>,
    /// The command that runs now has said what it changed.
    stated: bool,
}

struct Entry {
    kind: &'static str,
    record_id: i64,
    action: &'static str,
}

impl Tx {
    pub(super) fn new(caller: Caller, transaction: Transaction<'static, Postgres>) -> Self {
        Self {
            caller,
            transaction,
            failed: false,
            entries: Vec::new(),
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

    /// Says that readers of the change log do not need to know about this command. A command that
    /// calls neither this nor [`record`](Self::record) fails.
    pub fn nothing_to_record(&mut self) {
        self.stated = true;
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

    /// Finds errors that the command ignored, and writes the change log. The log comes last, when the
    /// command holds all of its locks, so entry IDs follow the order of the changes to a record.
    pub(super) async fn check(&mut self, command: &str) -> Result<(), CommandError> {
        if self.failed {
            return Err(CommandError::internal(
                "the command ignored a failed nested command",
            ));
        }
        self.check_stated(command)?;
        self.write_entries().await?;
        // After an ignored database error, `COMMIT` saves nothing and still reports success. This
        // statement fails then. It also runs delayed constraint checks while errors are still clear.
        sqlx::raw_sql("SET CONSTRAINTS ALL IMMEDIATE")
            .execute(self.db())
            .await?;
        Ok(())
    }

    async fn write_entries(&mut self) -> Result<(), CommandError> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let entries = std::mem::take(&mut self.entries);
        let kinds: Vec<_> = entries.iter().map(|entry| entry.kind).collect();
        let records: Vec<_> = entries.iter().map(|entry| entry.record_id).collect();
        let actions: Vec<_> = entries.iter().map(|entry| entry.action).collect();
        sqlx::query(
            "INSERT INTO kernel.change (kind, record_id, action)
             SELECT kind, record_id, action
             FROM unnest($1::text[], $2::bigint[], $3::text[])
                 WITH ORDINALITY AS entry (kind, record_id, action, position)
             ORDER BY position",
        )
        .bind(kinds)
        .bind(records)
        .bind(actions)
        .execute(self.db())
        .await?;
        Ok(())
    }

    pub(super) async fn commit(self) -> Result<(), sqlx::Error> {
        self.transaction.commit().await
    }
}
