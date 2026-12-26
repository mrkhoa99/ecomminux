use std::time::Duration;

use ecomminux_kernel::change::ReaderError;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::index::{IndexKind, Taken};
use tokio::time::sleep;

use crate::followers::{ASK_EVERY, FIRST_PAUSE, Following};

pub(crate) struct Indexing {
    pub(crate) kind: IndexKind,
    /// One line in the log is enough, although it asks again and again.
    pub(crate) has_warned: bool,
}

impl Following for Indexing {
    fn name(&self) -> &'static str {
        self.kind.name()
    }

    async fn run(&mut self, database: &Database, pause: &mut Duration) -> Result<(), ReaderError> {
        let index = self.kind.name();
        let mut indexer = match self.kind.take(database).await? {
            Taken::Yes(indexer) => indexer,
            Taken::Busy => return Ok(()),
            Taken::Newer => {
                if !self.has_warned {
                    tracing::warn!(index, "a newer version of the program keeps this index");
                }
                self.has_warned = true;
                return Ok(());
            }
        };
        tracing::info!(index, "follows changes");
        loop {
            if indexer.step().await? {
                *pause = FIRST_PAUSE;
            } else {
                sleep(ASK_EVERY).await;
            }
        }
    }
}
