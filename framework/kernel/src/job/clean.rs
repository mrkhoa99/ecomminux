//! What the platform itself removes every night. Each one is a job of its own, so that one that fails does not
//! stop the others.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Job, JobKind, Schedule, Work};
use crate::audit::KEEP_AUDIT;
use crate::change::KEEP_CHANGES;
use crate::command::{CommandError, KEEP_REQUESTS};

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

fn tell(what: &str, removed: u64) {
    if removed > 0 {
        tracing::info!(removed, "removed {what}");
    }
}

impl Job for RemoveOldRequests {
    const NAME: &'static str = "kernel.remove_old_requests";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = work.database().remove_old_requests(KEEP_REQUESTS).await?;
        tell("old retry keys", removed);
        Ok(())
    }
}

impl Job for RemoveOldChanges {
    const NAME: &'static str = "kernel.remove_old_changes";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = work.database().remove_old_changes(KEEP_CHANGES).await?;
        tell("old changes", removed);
        Ok(())
    }
}

impl Job for RemoveOldAudit {
    const NAME: &'static str = "kernel.remove_old_audit";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let removed = work.database().remove_old_audit(KEEP_AUDIT).await?;
        tell("old audit entries", removed);
        Ok(())
    }
}

impl Job for RemoveUnusedFiles {
    const NAME: &'static str = "kernel.remove_unused_files";
    const LIMIT: Duration = LONG;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        // A project whose modules accept no files has no storage for them.
        if let Some(files) = &work.files {
            tell("unused files", files.clean(work.database()).await?);
        }
        Ok(())
    }
}

pub(crate) fn kernel_jobs() -> Vec<JobKind> {
    vec![
        JobKind::of::<RemoveOldRequests>(),
        JobKind::of::<RemoveOldChanges>(),
        JobKind::of::<RemoveOldAudit>(),
        JobKind::of::<RemoveUnusedFiles>(),
    ]
}

/// One after the other, so that they do not make the database slow together.
pub(crate) fn kernel_schedules() -> Vec<Schedule> {
    vec![
        Schedule::daily(2, 10, &RemoveOldRequests),
        Schedule::daily(2, 20, &RemoveOldChanges),
        Schedule::daily(2, 30, &RemoveOldAudit),
        Schedule::daily(2, 40, &RemoveUnusedFiles),
    ]
}
