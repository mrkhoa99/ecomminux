//! Every change to shop data is a [`Command`]. [`Database::execute`] saves all of it or nothing.

mod database;
mod error;
mod guesses;
mod once;
mod problems;
mod tx;
mod version;

use std::future::Future;
use std::time::Duration;

use crate::access::Access;

pub use database::{Database, DryRun};
pub use error::{CommandError, Internal, Temporary};
pub use once::{Answer, KEEP_REQUESTS, Prepare, RetryKey};
pub use problems::{Problem, Problems};
pub use tx::{PlannedChange, Tx};
pub use version::Version;

/// One named change. The struct that implements it holds the input.
pub trait Command: Send + Sync {
    /// `<module>.<action>`, such as `catalog.create_product`.
    const NAME: &'static str;

    /// What a caller needs to run this command: a permission that a module declares, or
    /// [`Access::Public`]. Only the outer command is checked, not the ones it runs with [`Tx::run`].
    ///
    /// There is no default on purpose. A command without it does not compile:
    ///
    /// ```compile_fail
    /// use ecomminux_kernel::command::{Command, CommandError, Tx};
    ///
    /// struct Forgets;
    /// impl Command for Forgets {
    ///     const NAME: &'static str = "test.forgets";
    ///     type Output = ();
    ///     async fn run(&self, _: &mut Tx) -> Result<(), CommandError> {
    ///         Ok(())
    ///     }
    /// }
    /// ```
    const ACCESS: Access;

    /// The longest time that the command may take, with all attempts. Only the outer command's limit
    /// counts.
    const LIMIT: Duration = Duration::from_secs(5);

    type Output: Send;

    /// Checks the input without the database. Reports every problem, not only the first.
    fn validate(&self, _problems: &mut Problems) {}

    /// Makes the change, and says what changed with [`Tx::record`]. It can run more than once, each time in a new transaction. Do not call a
    /// network service here, because the transaction holds locks.
    fn run(&self, tx: &mut Tx) -> impl Future<Output = Result<Self::Output, CommandError>> + Send;
}
