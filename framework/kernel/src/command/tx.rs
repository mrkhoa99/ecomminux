use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};

use super::{Command, CommandError, Problems};

/// The open transaction of a command. Only [`Database::execute`](super::Database::execute) can make
/// one, and only it can save.
pub struct Tx {
    transaction: Transaction<'static, Postgres>,
    failed: bool,
}

impl Tx {
    pub(super) fn new(transaction: Transaction<'static, Postgres>) -> Self {
        Self {
            transaction,
            failed: false,
        }
    }

    /// The connection, for sqlx queries. Do not run `COMMIT` or `ROLLBACK` on it.
    pub fn db(&mut self) -> &mut PgConnection {
        &mut self.transaction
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
        let output = command.run(self).await?;
        self.failed = failed_before;
        Ok(output)
    }

    /// Finds errors that the command ignored.
    pub(super) async fn check(&mut self) -> Result<(), CommandError> {
        if self.failed {
            return Err(CommandError::internal(
                "the command ignored a failed nested command",
            ));
        }
        // After an ignored database error, `COMMIT` saves nothing and still reports success. This
        // statement fails then. It also runs delayed constraint checks while errors are still clear.
        sqlx::raw_sql("SET CONSTRAINTS ALL IMMEDIATE")
            .execute(self.db())
            .await?;
        Ok(())
    }

    pub(super) async fn commit(self) -> Result<(), sqlx::Error> {
        self.transaction.commit().await
    }
}
