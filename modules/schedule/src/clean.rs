//! What is too old goes away every night. Each part is a job of its own, so that one that fails does not stop the others.

use std::time::Duration;

use audit::api::{KEEP_ENTRIES, remove_old_entries};
use ecomminux_kernel::change::KEEP_CHANGES;
use ecomminux_kernel::command::{CommandError, KEEP_REQUESTS};
use ecomminux_kernel::job::{Job, JobKind, Work};
use serde::{Deserialize, Serialize};

use crate::api::Schedule;
use crate::log::remove_old_runs;

/// The first time, there can be very much. What was removed stays removed if it takes longer.
const LONG: Duration = Duration::from_secs(60 * 60);

#[derive(Serialize, Deserialize)]
struct RemoveOldRequests;

#[derive(Serialize, Deserialize)]
struct RemoveOldChanges;

#[derive(Serialize, Deserialize)]
struct RemoveOldAudit;

#[derive(Serialize, Deserialize)]
struct RemoveUnusedFiles;

#[derive(Serialize, Deserialize)]
struct RemoveOldRuns;

fn tell(what: &str, removed: u64) {
    if removed > 0 {
        tracing::info!(removed, "removed {what}");
    }
}

impl Job for RemoveOldRequests {
    const NAME: &'static str = "schedule.remove_old_requests";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = work.database().remove_old_requests(KEEP_REQUESTS).await?;
        tell("old retry keys", removed);
        Ok(())
    }
}

impl Job for RemoveOldChanges {
    const NAME: &'static str = "schedule.remove_old_changes";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = work.database().remove_old_changes(KEEP_CHANGES).await?;
        tell("old changes", removed);
        Ok(())
    }
}

impl Job for RemoveOldAudit {
    const NAME: &'static str = "schedule.remove_old_audit";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = remove_old_entries(work.database(), KEEP_ENTRIES).await?;
        tell("old audit entries", removed);
        Ok(())
    }
}

impl Job for RemoveOldRuns {
    const NAME: &'static str = "schedule.remove_old_runs";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        tell("old runs", remove_old_runs(work.database()).await?);
        Ok(())
    }
}

impl Job for RemoveUnusedFiles {
    const NAME: &'static str = "schedule.remove_unused_files";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        tell("unused files", work.remove_unused_files().await?);
        Ok(())
    }
}

pub(crate) fn jobs() -> Vec<JobKind> {
    vec![
        JobKind::of::<RemoveOldRequests>(),
        JobKind::of::<RemoveOldChanges>(),
        JobKind::of::<RemoveOldAudit>(),
        JobKind::of::<RemoveUnusedFiles>(),
        JobKind::of::<RemoveOldRuns>(),
    ]
}

/// One after the other, so that they do not make the database slow together.
#[rustfmt::skip]
pub(crate) fn schedules() -> Vec<Schedule> {
    vec![
        Schedule::daily(2, 10, &RemoveOldRequests, "Removes retry keys after 1 day"),
        Schedule::daily(2, 20, &RemoveOldChanges, "Removes entries of the change log after 7 days"),
        Schedule::daily(2, 30, &RemoveOldAudit, "Removes audit entries after 1 year"),
        Schedule::daily(2, 40, &RemoveUnusedFiles, "Removes files that nothing has used for a day"),
        Schedule::daily(2, 50, &RemoveOldRuns, "Removes runs from this log after 30 days"),
    ]
}
