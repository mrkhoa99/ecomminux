//! Something that a module does again and again, such as looking whether it is time for something.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use crate::command::{CommandError, Database};

type Doing = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send>>;

/// Work that every worker repeats, in the list of [`Module::rounds`](crate::Module::rounds).
///
/// All copies of the program do it, also at the same moment. So it should only look, and leave the work to a job.
#[derive(Clone)]
pub struct Round {
    name: &'static str,
    every: Duration,
    run: Arc<dyn Fn(Database) -> Doing + Send + Sync>,
}

impl Round {
    /// `name` is `<module>.<round>`, for the log. `every` is the pause after each time, at least one second.
    pub fn new<F, W>(name: &'static str, every: Duration, run: F) -> Self
    where
        F: Fn(Database) -> W + Send + Sync + 'static,
        W: Future<Output = Result<(), CommandError>> + Send + 'static,
    {
        Self {
            name,
            every,
            run: Arc::new(move |database| Box::pin(run(database))),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn every(&self) -> Duration {
        self.every
    }

    /// Does it once.
    pub async fn run(&self, database: &Database) -> Result<(), CommandError> {
        (self.run)(database.clone()).await
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        (self.every < Duration::from_secs(1)).then_some("the pause must be at least one second")
    }
}

impl fmt::Debug for Round {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Round({})", self.name)
    }
}
