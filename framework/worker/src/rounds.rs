use std::time::Duration;

use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::{Round, without_panic};
use tokio::time::{sleep, timeout};

use crate::longer;

/// A round only looks. One that takes longer hangs.
const LIMIT: Duration = Duration::from_secs(60);

/// Never ends. It can be stopped at any moment.
pub(crate) async fn keep_doing(database: Database, round: Round) {
    let mut pause = round.every();
    loop {
        let error = match timeout(LIMIT, without_panic(round.run(&database))).await {
            Ok(Some(Ok(()))) => {
                pause = round.every();
                sleep(pause).await;
                continue;
            }
            Ok(Some(Err(error))) => error,
            Ok(None) => CommandError::internal("a panic ended the round"),
            Err(_) => CommandError::Temporary(Temporary::TimeLimit),
        };
        let seconds = pause.as_secs();
        tracing::warn!(round = round.name(), ?error, "tries again in {seconds} s");
        sleep(pause).await;
        pause = longer(pause).max(round.every());
    }
}
