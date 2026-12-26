use std::time::Duration;

use ecomminux_kernel::change::{Follower, ReaderError};
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::without_panic;
use tokio::time::sleep;

use crate::longer;

/// How long a change waits at most, if nothing is in the way.
pub(crate) const ASK_EVERY: Duration = Duration::from_millis(500);

/// While another copy does the work, this one asks whether it still does.
const TAKE_OVER_EVERY: Duration = Duration::from_secs(5);

pub(crate) const FIRST_PAUSE: Duration = Duration::from_secs(1);

const CHANGES_AT_ONCE: u32 = 500;

/// Work that follows the change log.
pub(crate) trait Following: Send {
    fn name(&self) -> &'static str;

    /// Ends without an error only if another copy does the work. Resets the pause after a success.
    fn run(
        &mut self,
        database: &Database,
        pause: &mut Duration,
    ) -> impl Future<Output = Result<(), ReaderError>> + Send;
}

/// Never ends. A failure is tried again for ever, because passing over a change would make the result
/// wrong.
pub(crate) async fn keep_following(database: Database, mut following: impl Following) {
    let name = following.name();
    let mut pause = FIRST_PAUSE;
    loop {
        let work = without_panic(following.run(&database, &mut pause));
        let panic = || CommandError::internal("a panic ended the follower").into();
        let error: ReaderError = match work.await {
            Some(Ok(())) => {
                sleep(TAKE_OVER_EVERY).await;
                continue;
            }
            Some(Err(error)) => error,
            None => panic(),
        };
        let seconds = pause.as_secs();
        tracing::warn!(follower = name, ?error, "tries again in {seconds} s");
        sleep(pause).await;
        pause = longer(pause);
    }
}

impl Following for Follower {
    fn name(&self) -> &'static str {
        Follower::name(self)
    }

    async fn run(&mut self, database: &Database, pause: &mut Duration) -> Result<(), ReaderError> {
        let follower = Follower::name(self);
        let Some(mut reader) = database.reader(follower, self.kinds()).await? else {
            return Ok(());
        };
        tracing::info!(follower, "follows changes");
        loop {
            match reader.next(CHANGES_AT_ONCE).await {
                Ok(batch) if batch.is_empty() => sleep(ASK_EVERY).await,
                Ok(batch) => {
                    self.update(&mut reader, &batch).await?;
                    *pause = FIRST_PAUSE;
                }
                Err(ReaderError::MustRebuild) => {
                    tracing::info!(follower, "builds everything");
                    reader.begin_rebuild().await?;
                    self.build(database).await?;
                    reader.finish_rebuild().await?;
                }
                Err(error) => return Err(error),
            }
        }
    }
}
