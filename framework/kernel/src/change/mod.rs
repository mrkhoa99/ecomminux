//! The change log. Commands write it with [`Tx::record`](crate::command::Tx::record), and a
//! [`Reader`] follows it without missing a change.

mod follow;
mod keep;
mod reader;

use std::time::SystemTime;

pub use follow::{Follow, Follower};
pub use keep::{KEEP_CHANGES, ReaderStatus};
pub use reader::{Batch, Reader, ReaderError};

/// One saved change to one record. It does not hold the new values, so load the record when you need
/// them. The record may have changed again, or be gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Unique. After a crash, the same entry can arrive again with the same ID.
    pub id: i64,
    /// `<module>.<record>`, such as `catalog.product`.
    pub kind: String,
    pub record_id: i64,
    /// Such as `created` or `edited`.
    pub action: String,
    pub saved_at: SystemTime,
}
