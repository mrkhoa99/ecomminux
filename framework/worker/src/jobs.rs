use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::job::{FOLLOWED, Failure, JobKind, TakenJob, Work};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tracing::{Instrument, Span};

use crate::{Worker, longer};

/// How long a job waits at most, if a place is free.
const ASK_EVERY: Duration = Duration::from_secs(1);

/// How long running jobs may go on when the worker stops.
const STOP_WITHIN: Duration = Duration::from_secs(5);

/// The places of one kind on this worker. A permit is one place, and comes back when its job ends.
struct Places {
    kind: JobKind,
    free: Arc<Semaphore>,
}

fn places(worker: &Worker) -> Vec<Places> {
    let places = |kind: &JobKind| Places {
        kind: *kind,
        free: Arc::new(Semaphore::new(kind.at_once() as usize)),
    };
    worker.jobs.iter().map(places).collect()
}

/// Works until `stopped` is true, and until all jobs have ended or were given back.
pub(crate) async fn run(worker: &Worker, mut stopped: watch::Receiver<bool>) {
    let places = places(worker);
    let mut running = JoinSet::new();
    let mut pause = ASK_EVERY;
    while !places.is_empty() && !*stopped.borrow() {
        let wait = match start_next(worker, &places, &stopped, &mut running).await {
            Ok(_) => {
                pause = ASK_EVERY;
                ASK_EVERY
            }
            Err(error) => {
                let seconds = pause.as_secs();
                tracing::warn!(?error, "cannot take jobs, tries again in {seconds} s");
                let wait = pause;
                pause = longer(pause);
                wait
            }
        };
        tokio::select! {
            () = sleep(wait) => {}
            // Its place is free now.
            Some(_) = running.join_next(), if wait == ASK_EVERY => {}
            _ = stopped.changed() => {}
        }
        while running.try_join_next().is_some() {}
    }
    if places.is_empty() {
        let _ = stopped.wait_for(|stopped| *stopped).await;
    }
    while running.join_next().await.is_some() {}
}

pub(crate) async fn run_waiting(worker: &Worker) -> usize {
    let places = places(worker);
    let (_stop, stopped) = watch::channel(false);
    let mut running = JoinSet::new();
    let mut all = 0;
    loop {
        match start_next(worker, &places, &stopped, &mut running).await {
            Ok(started) => all += started,
            Err(error) => {
                tracing::warn!(?error, "cannot take jobs");
                return all;
            }
        }
        if running.join_next().await.is_none() {
            return all;
        }
    }
}

/// Takes jobs for all free places, and returns how many.
async fn start_next(
    worker: &Worker,
    places: &[Places],
    stopped: &watch::Receiver<bool>,
    running: &mut JoinSet<()>,
) -> Result<usize, CommandError> {
    let free: Vec<_> = places
        .iter()
        .map(|place| (place.kind.name(), place.free.available_permits()))
        .filter(|(_, free)| *free > 0)
        .map(|(kind, free)| (kind, u32::try_from(free).unwrap_or(u32::MAX)))
        .collect();
    if free.is_empty() {
        return Ok(0);
    }
    // Before the question, so this is never later than the time in the database.
    let taken_at = Instant::now();
    let jobs = worker.database.take_jobs(&free, worker.keep).await?;
    let count = jobs.len();
    for job in jobs {
        let place = places.iter().find(|place| place.kind.name() == job.kind);
        let Some(place) = place else { continue };
        // Only this task takes permits, so there is one.
        let Ok(permit) = Arc::clone(&place.free).try_acquire_owned() else {
            continue;
        };
        let attempt = Attempt {
            database: worker.database.clone(),
            work: job.work(&place.kind, &worker.database, worker.files.clone()),
            kind: place.kind,
            id: job.id,
            attempts: job.attempts,
            keep: worker.keep,
            until: taken_at + worker.keep,
        };
        let span = if job.followed {
            tracing::info_span!(target: FOLLOWED, "followed_job", job = job.kind)
        } else {
            Span::none()
        };
        let attempt = attempt.run(job, stopped.clone(), permit);
        running.spawn(attempt.instrument(span));
    }
    Ok(count)
}

/// One attempt of one job.
struct Attempt {
    database: Database,
    work: Arc<Work>,
    kind: JobKind,
    id: i64,
    attempts: i32,
    keep: Duration,
    /// Until then, no other worker can take the job.
    until: Instant,
}

enum Ending {
    Done(Result<(), CommandError>),
    /// Another worker may have the job.
    Lost,
    /// This worker stops.
    Stopped,
}

/// Stops the task when it is dropped.
struct Task(JoinHandle<Option<Result<(), CommandError>>>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Attempt {
    async fn run(
        mut self,
        job: TakenJob,
        stopped: watch::Receiver<bool>,
        _place: OwnedSemaphorePermit,
    ) {
        let started = Instant::now();
        if job.followed {
            let (name, attempts) = (self.kind.name(), self.attempts);
            tracing::info!(job = name, id = self.id, attempts, "job begins");
        }
        let is_too_often =
            u32::try_from(self.attempts).is_ok_and(|attempts| attempts > self.kind.attempts());
        let ending = if is_too_often {
            // The program ended during the last attempt, so nobody could write down a reason.
            let reason = "the program ended during the last attempt";
            Ending::Done(Err(CommandError::internal(reason)))
        } else {
            self.work(job, stopped).await
        };
        let result = self.save(ending).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            job = self.kind.name(),
            id = self.id,
            attempts = self.attempts,
            duration_ms,
            result,
            "job"
        );
    }

    /// Runs the job in a task of its own, and renews it meanwhile.
    async fn work(&mut self, job: TakenJob, mut stopped: watch::Receiver<bool>) -> Ending {
        let (kind, work) = (self.kind, Arc::clone(&self.work));
        let limited = async move { timeout(kind.limit(), kind.run(work, job.input)).await };
        // What the job writes to the log belongs to its span.
        let task = tokio::spawn(async move { limited.await.ok() }.in_current_span());
        let mut task = Task(task);
        let stop = async move {
            // An error means that the sender is gone, which also means stop.
            let _ = stopped.wait_for(|stopped| *stopped).await;
            sleep(STOP_WITHIN).await;
        };
        tokio::pin!(stop);
        let mut next = Instant::now() + self.keep / 3;
        loop {
            tokio::select! {
                ended = &mut task.0 => {
                    let too_slow = CommandError::Temporary(Temporary::TimeLimit);
                    let panic = |_| Some(Err(CommandError::internal("a panic ended the job")));
                    return Ending::Done(ended.unwrap_or_else(panic).unwrap_or(Err(too_slow)));
                }
                () = &mut stop => return Ending::Stopped,
                () = sleep_until(self.until) => return Ending::Lost,
                () = sleep_until(next) => {}
            }
            let asked_at = Instant::now();
            let renew = self.database.renew_job(self.id, self.attempts, self.keep);
            // The job goes on in its task, but it must not go on after `until`.
            tokio::select! {
                renewed = renew => match renewed {
                    Ok(true) => {
                        self.until = asked_at + self.keep;
                        next = asked_at + self.keep / 3;
                    }
                    // It is also gone if the job has just ended it with a command.
                    Ok(false) if self.work.is_finished() => next = self.until,
                    Ok(false) => return self.after_lost(&mut task).await,
                    Err(_) => next = Instant::now() + self.keep / 12,
                },
                () = sleep_until(self.until) => return Ending::Lost,
            }
        }
    }

    /// The job is gone from the table. Either another worker has it, or the command that ends it was saved
    /// a moment ago, and the task will soon know.
    async fn after_lost(&self, task: &mut Task) -> Ending {
        match timeout(Duration::from_secs(1), &mut task.0).await {
            Ok(Ok(Some(result))) if self.work.is_finished() => Ending::Done(result),
            _ => Ending::Lost,
        }
    }

    /// Writes down how it ended, and gives a word for the log.
    async fn save(&self, ending: Ending) -> &'static str {
        if self.work.is_finished() {
            if let Ending::Done(Err(error)) = ending {
                let job = self.kind.name();
                tracing::warn!(job, id = self.id, ?error, "failed after its end was saved");
            }
            return "done";
        }
        let (word, saved) = match ending {
            Ending::Done(Ok(())) => {
                let end = || self.database.end_job(self.id, self.attempts);
                ("done", self.patiently(end).await)
            }
            Ending::Done(Err(error)) => {
                let failure = self.kind.after(&error, self.attempts);
                let word = match failure {
                    Failure::TryAgain => "failed",
                    Failure::GiveUp => "given_up",
                };
                let job = self.kind.name();
                tracing::warn!(job, id = self.id, ?error, "job {word}");
                let (id, attempts) = (self.id, self.attempts);
                let fail = || self.database.fail_job(id, attempts, &error, failure);
                (word, self.patiently(fail).await)
            }
            Ending::Stopped => {
                let give_back = || self.database.give_back_job(self.id, self.attempts);
                ("given_back", self.patiently(give_back).await)
            }
            Ending::Lost => ("lost", true),
        };
        if saved { word } else { "lost" }
    }

    /// Tries again while the database is away, as long as this worker has the job. If it does not
    /// succeed, the job runs again.
    async fn patiently<W>(&self, step: impl Fn() -> W) -> bool
    where
        W: Future<Output = Result<bool, CommandError>>,
    {
        loop {
            match step().await {
                Ok(saved) => return saved,
                Err(_) if Instant::now() + ASK_EVERY < self.until => sleep(ASK_EVERY).await,
                Err(_) => return false,
            }
        }
    }
}
