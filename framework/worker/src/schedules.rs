use std::time::Duration;

use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::job::Schedule;
use tokio::time::sleep;

use crate::longer;

const LOOK_EVERY: Duration = Duration::from_secs(10);

/// Adds the jobs of the schedules on time, for ever. It can be stopped at any moment.
pub(crate) async fn keep_adding(database: Database, schedules: Vec<Schedule>) {
    let mut has_begun = false;
    let mut pause = LOOK_EVERY;
    loop {
        match look(&database, &schedules, &mut has_begun).await {
            Ok(()) => pause = LOOK_EVERY,
            Err(error) => {
                pause = longer(pause);
                let seconds = pause.as_secs();
                tracing::warn!(
                    ?error,
                    "cannot add scheduled jobs, tries again in {seconds} s"
                );
            }
        }
        sleep(pause).await;
    }
}

async fn look(
    database: &Database,
    schedules: &[Schedule],
    has_begun: &mut bool,
) -> Result<(), CommandError> {
    if !*has_begun {
        database.begin_schedules(schedules).await?;
        *has_begun = true;
    }
    database.add_scheduled_jobs(schedules).await.map(drop)
}
