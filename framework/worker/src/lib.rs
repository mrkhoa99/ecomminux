//! Runs the background work of the modules: jobs that commands left behind or that a schedule adds, followers of
//! the change log, and indexes. Any number of copies of the program can do this at the same time.

mod followers;
mod indexes;
mod jobs;
mod schedules;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::Registry;
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::file::FileWork;
use ecomminux_kernel::index::IndexKind;
use ecomminux_kernel::job::{JobKind, Schedule};
use indexes::Indexing;
use tokio::sync::watch;
use tokio::task::JoinSet;

/// How long a worker has a job before it must renew it. After a crash, another worker waits this long.
const KEEP: Duration = Duration::from_secs(60);

/// The longest pause after a failure of the database or of a follower.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Does the background work of a project.
#[derive(Debug)]
pub struct Worker {
    database: Database,
    jobs: Vec<JobKind>,
    schedules: Vec<Schedule>,
    followers: Vec<Follower>,
    indexes: Vec<IndexKind>,
    files: Option<Arc<dyn FileWork>>,
    keep: Duration,
}

impl Worker {
    /// `database` should not be the one that answers requests, so that background work never takes
    /// their connections.
    pub fn new(database: Database, registry: &Registry) -> Self {
        Self {
            database,
            jobs: registry.jobs().to_vec(),
            schedules: registry.schedules().to_vec(),
            followers: registry.followers().to_vec(),
            indexes: registry.indexes().to_vec(),
            files: None,
            keep: KEEP,
        }
    }

    /// For jobs that fetch files or make smaller copies of images.
    #[must_use]
    pub fn with_files(self, files: Arc<dyn FileWork>) -> Self {
        let files = Some(files);
        Self { files, ..self }
    }

    /// For tests: a crash is noticed after this time, and not after a minute.
    #[must_use]
    pub fn keep_jobs_for(self, keep: Duration) -> Self {
        Self { keep, ..self }
    }

    /// Works until `stopped` is true. Then it takes nothing new, gives running jobs 5 seconds to end,
    /// and gives the others back.
    pub async fn run(&self, stopped: watch::Receiver<bool>) {
        // Dropping it stops the followers. That is safe at any moment.
        let mut followers = JoinSet::new();
        for follower in &self.followers {
            let work = followers::keep_following(self.database.clone(), *follower);
            followers.spawn(work);
        }
        for index in &self.indexes {
            let indexing = Indexing {
                kind: *index,
                has_warned: false,
            };
            followers.spawn(followers::keep_following(self.database.clone(), indexing));
        }
        let schedules = self.schedules.clone();
        followers.spawn(schedules::keep_adding(self.database.clone(), schedules));
        jobs::run(self, stopped).await;
    }

    /// For tests of modules: runs every job that is due, also those that these jobs add, and returns how
    /// often a job ran. A job that failed is not due again at once.
    pub async fn run_waiting_jobs(&self) -> usize {
        jobs::run_waiting(self).await
    }
}

/// Twice as long after each failure.
fn longer(pause: Duration) -> Duration {
    (pause * 2).min(LONGEST_PAUSE)
}
