//! Copies of data in a form that is fast to read. The platform keeps them up to date, and builds them
//! again while they are read.

mod look;
mod steps;

use std::fmt;
use std::pin::Pin;
use std::time::Duration;

use crate::change::Change;
use crate::command::{Command, CommandError, Database, Temporary};

pub use look::IndexStatus;
pub use steps::{Indexer, Taken};

use steps::{Guard, Written};

/// One of the two places of an index. One is read, while the other one may be filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    number: i16,
    is_read: bool,
}

impl Slot {
    /// 0 or 1, for a column of the module's table.
    pub fn number(self) -> i16 {
        self.number
    }

    /// False while the place is being filled. Then nothing that readers see changes, so a write needs to
    /// clear no kept answers. When the place is complete, the platform clears the tag with the name of the
    /// index.
    pub fn is_read(self) -> bool {
        self.is_read
    }

    fn read(number: i16) -> Self {
        let is_read = true;
        Self { number, is_read }
    }

    fn filled(number: i16) -> Self {
        let is_read = false;
        Self { number, is_read }
    }
}

/// An index of a module. The platform runs its work on one worker at a time, and never two parts of it at
/// the same moment.
pub trait Index: 'static {
    /// `<module>.<index>`, such as `search.products`.
    const NAME: &'static str;

    /// From 1. Count it up when the content must change, and everything is built again. Programs with the
    /// old version may still read the index then, so new columns must not disturb them.
    const VERSION: i32;

    /// The changes to follow, such as `catalog.product`. Every kind if it is empty.
    const KINDS: &'static [&'static str];

    /// How long the old place stays after a rebuild. It must be longer than the slowest read.
    const KEEP_OLD: Duration = Duration::from_secs(60);

    type Write: Command;
    type Empty: Command;

    /// The records to write again after these changes. Usually, they are the changed ones. The list can
    /// be long, and can name a record more than once. Put the changed records first: the first 500 are
    /// written at once, and the others in parts, between newer changes.
    fn affected(
        database: &Database,
        changes: &[Change],
    ) -> impl Future<Output = Result<Vec<i64>, CommandError>> + Send {
        let _ = database;
        let records = changes.iter().map(|change| change.record_id).collect();
        async { Ok(records) }
    }

    /// The next records after this ID, in the order of their IDs. Fewer than `limit` mean that there are no
    /// more, so leave out none, or do it in the query.
    fn records(
        database: &Database,
        after: i64,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<i64>, CommandError>> + Send;

    /// Writes the current data of these records, and removes those that are gone. It must load the data
    /// itself. The same records can come again.
    fn write(slot: Slot, records: &[i64]) -> Self::Write;

    /// Removes everything from this place, which nobody reads.
    fn empty(slot: Slot) -> Self::Empty;

    /// The tables of this place. The platform locks them before they are emptied. Before the place is
    /// read, it collects statistics about them, so that PostgreSQL reads them in the best way from the
    /// beginning.
    fn tables(slot: Slot) -> &'static [&'static str];
}

type WriteFn = for<'a> fn(&'a Database, Guard, &'a [Slot], &'a [i64], Written) -> Doing<'a, ()>;
type Doing<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

/// An index in the list of a module, see [`Module::indexes`](crate::Module::indexes).
#[derive(Clone, Copy)]
pub struct IndexKind {
    name: &'static str,
    version: i32,
    kinds: &'static [&'static str],
    keep_old: Duration,
    affected: for<'a> fn(&'a Database, &'a [Change]) -> Doing<'a, Vec<i64>>,
    records: for<'a> fn(&'a Database, i64, i64) -> Doing<'a, Vec<i64>>,
    write: WriteFn,
    empty: for<'a> fn(&'a Database, Guard, Slot, i32) -> Doing<'a, bool>,
    tables: fn(Slot) -> &'static [&'static str],
}

impl IndexKind {
    pub fn of<I: Index>() -> Self {
        Self {
            name: I::NAME,
            version: I::VERSION,
            kinds: I::KINDS,
            keep_old: I::KEEP_OLD,
            affected: |database, changes| Box::pin(I::affected(database, changes)),
            records: |database, after, limit| Box::pin(I::records(database, after, limit)),
            write: |database, guard, slots, records, written| {
                let commands = slots.iter().map(|slot| I::write(*slot, records)).collect();
                Box::pin(steps::write(database, guard, commands, records, written))
            },
            empty: |database, guard, slot, version| {
                Box::pin(steps::begin(
                    database,
                    guard,
                    I::empty(slot),
                    I::tables(slot),
                    slot,
                    version,
                ))
            },
            tables: I::tables,
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn has_version(&self) -> bool {
        self.version > 0
    }
}

impl fmt::Debug for IndexKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IndexKind({})", self.name)
    }
}

impl Database {
    /// The place of an index to read. Ask again for each request, because a rebuild changes it.
    pub async fn index_slot<I: Index>(&self) -> Result<Slot, CommandError> {
        self.index_slot_since::<I>(1).await
    }

    /// The same for what the index only has since this version. After an update of the program, the client
    /// hears that it should try again, until everything is built with it.
    pub async fn index_slot_since<I: Index>(&self, version: i32) -> Result<Slot, CommandError> {
        let sql = "SELECT slot FROM kernel.index_state WHERE name = $1 AND version >= $2";
        let slot: Option<Option<i16>> = sqlx::query_scalar(sql)
            .bind(I::NAME)
            .bind(version)
            .fetch_optional(self.read())
            .await?;
        let not_ready = CommandError::Temporary(Temporary::Unavailable);
        slot.flatten().map(Slot::read).ok_or(not_ready)
    }
}
