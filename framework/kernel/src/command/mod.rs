//! Every change to shop data is a [`Command`]. [`Database::execute`] saves all of it or nothing.

mod database;
mod error;
mod once;
mod problems;
mod tx;
mod version;

use std::future::Future;
use std::time::Duration;

pub use database::Database;
pub use error::{CommandError, Internal, Temporary};
pub use once::{Answer, KEEP_REQUESTS, RetryKey};
pub use problems::{Problem, Problems};
pub use tx::Tx;
pub use version::Version;

/// One named change. The struct that implements it holds the input.
pub trait Command: Send + Sync {
    /// `<module>.<action>`, such as `catalog.create_product`.
    const NAME: &'static str;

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
