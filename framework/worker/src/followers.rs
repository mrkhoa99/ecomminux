use std::time::Duration;

use ecomminux_kernel::change::{Follower, ReaderError};
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::without_panic;
use tokio::time::sleep;

use crate::longer;

/// How long a change waits at most, if nothing is in the way.
const ASK_EVERY: Duration = Duration::from_millis(500);

/// While another copy does the work, this one asks whether it still does.
const TAKE_OVER_EVERY: Duration = Duration::from_secs(5);

const FIRST_PAUSE: Duration = Duration::from_secs(1);

const CHANGES_AT_ONCE: u32 = 500;

/// Never ends. A failure is tried again for ever, because passing over a change would make the result
/// wrong.
pub(crate) async fn keep_following(database: Database, follower: Follower) {
    let mut pause = FIRST_PAUSE;
    loop {
        let work = without_panic(follow(&database, &follower, &mut pause));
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
        tracing::warn!(
            follower = follower.name(),
            ?error,
            "tries again in {seconds} s"
        );
        sleep(pause).await;
        pause = longer(pause);
    }
}

/// Ends without an error only if another copy does the work.
async fn follow(
    database: &Database,
    follower: &Follower,
    pause: &mut Duration,
) -> Result<(), ReaderError> {
    let Some(mut reader) = database.reader(follower.name(), follower.kinds()).await? else {
        return Ok(());
    };
    tracing::info!(follower = follower.name(), "follows changes");
    loop {
        match reader.next(CHANGES_AT_ONCE).await {
            Ok(batch) if batch.is_empty() => sleep(ASK_EVERY).await,
            Ok(batch) => {
                follower.update(&mut reader, &batch).await?;
                *pause = FIRST_PAUSE;
            }
            Err(ReaderError::MustRebuild) => {
                tracing::info!(follower = follower.name(), "builds everything");
                reader.begin_rebuild().await?;
                follower.build(database).await?;
                reader.finish_rebuild().await?;
            }
            Err(error) => return Err(error),
        }
    }
}
