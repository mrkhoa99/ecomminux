use std::fmt;
use std::pin::Pin;

use super::{Batch, Change, Reader, ReaderError};
use crate::command::{Command, CommandError, Database};

/// Work that a module does for every change of some kinds of records, such as keeping a search index up
/// to date. The platform runs it on one worker at a time, for as long as the shop runs.
pub trait Follow: 'static {
    /// `<module>.<follower>`, such as `search.products`. With a new name, it builds everything again.
    const NAME: &'static str;

    /// Such as `catalog.product`. Every kind if it is empty.
    const KINDS: &'static [&'static str];

    /// It is saved together with the place in the change log, so it counts exactly once.
    type Update: Command;

    /// The command for some changes. It must load the current data, because a record may have changed
    /// again or be gone. The same record can be in the list more than once.
    fn update(changes: &[Change]) -> Self::Update;

    /// Builds the result from the existing data. It runs at the first start, and when changes were
    /// missed. The old result is still there then. Changes that happen meanwhile come afterwards.
    fn build(database: &Database) -> impl Future<Output = Result<(), CommandError>> + Send;
}

type Doing<'a, E> = Pin<Box<dyn Future<Output = Result<(), E>> + Send + 'a>>;

/// A follower in the list of a module, see [`Module::followers`](crate::Module::followers).
#[derive(Clone, Copy)]
pub struct Follower {
    name: &'static str,
    kinds: &'static [&'static str],
    update: for<'a> fn(&'a mut Reader, &'a Batch) -> Doing<'a, ReaderError>,
    build: for<'a> fn(&'a Database) -> Doing<'a, CommandError>,
}

impl Follower {
    pub fn of<F: Follow>() -> Self {
        Self {
            name: F::NAME,
            kinds: F::KINDS,
            update: |reader, batch| {
                Box::pin(async move {
                    let update = F::update(batch.changes());
                    reader.finish_with(batch, &update).await?;
                    Ok(())
                })
            },
            build: |database| Box::pin(F::build(database)),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn kinds(&self) -> &'static [&'static str] {
        self.kinds
    }

    /// Runs the command for these changes, and moves the reader behind them.
    pub async fn update(&self, reader: &mut Reader, batch: &Batch) -> Result<(), ReaderError> {
        (self.update)(reader, batch).await
    }

    pub async fn build(&self, database: &Database) -> Result<(), CommandError> {
        (self.build)(database).await
    }
}

impl fmt::Debug for Follower {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Follower({})", self.name)
    }
}
