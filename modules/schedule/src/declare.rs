use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{AdjustPlace, Hook, Hooks};
use ecomminux_kernel::job::{AnyJob, Job, JobKind};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Workers look every 10 seconds, so a shorter time would not be exact.
const SHORTEST: Duration = Duration::from_secs(60);

const LONGEST: Duration = Duration::from_secs(366 * 24 * 60 * 60);

/// Is private, so that [`add_schedules`] is the only way in.
pub(crate) const SCHEDULES: AdjustPlace<(), All> = AdjustPlace::new(
    "schedule.schedules",
    "Adds jobs that run at a fixed time",
    |(), _| true,
);

/// Adds schedules to the project. Put the result in the list of [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn add_schedules(schedules: Vec<Schedule>) -> Hook {
    Hook::adjust(&SCHEDULES, move |(), mut all: All| {
        all.list.extend(schedules.iter().cloned());
        Ok(all)
    })
}

/// When a job is added without a command. The job must be in [`Module::jobs`](ecomminux_kernel::Module::jobs).
///
/// If no worker runs at that time, the job is added once as soon as there is one again. If the last one has not ended yet, no
/// other one is added.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub(crate) job: AnyJob,
    pub(crate) description: &'static str,
    pub(crate) every: Duration,
    /// The hour and the minute, if it is once a day.
    daily: Option<(u8, u8)>,
}

impl Schedule {
    /// Always after this time, counted from midnight in UTC. So with an hour, it is at every full hour. `description` is
    /// a short text for staff.
    pub fn every<J: Job>(every: Duration, job: &J, description: &'static str) -> Self {
        Self {
            job: AnyJob::of(job),
            description,
            every,
            daily: None,
        }
    }

    /// Once a day at this time, in the time zone of the shop. Staff can choose another time.
    pub fn daily<J: Job>(hour: u8, minute: u8, job: &J, description: &'static str) -> Self {
        Self {
            daily: Some((hour, minute)),
            ..Self::every(DAY, job, description)
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        self.job.kind()
    }

    /// For `schedule.next_time`.
    pub(crate) fn seconds(&self) -> i64 {
        i64::try_from(self.every.as_secs()).unwrap_or(i64::MAX)
    }

    /// The time of the day, such as `02:10`, unless staff have chosen another one.
    pub(crate) fn usual_time(&self) -> Option<String> {
        self.daily
            .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
    }

    /// Another rule means that the next time must be calculated again.
    pub(crate) fn rule(&self) -> String {
        match self.usual_time() {
            Some(time) => format!("daily {time}"),
            None => format!("every {}", self.every.as_secs()),
        }
    }

    fn problem(&self) -> Option<&'static str> {
        if !(SHORTEST..=LONGEST).contains(&self.every) || self.every.subsec_nanos() > 0 {
            Some("the time must be whole seconds, from one minute to 366 days")
        } else if self
            .daily
            .is_some_and(|(hour, minute)| hour > 23 || minute > 59)
        {
            Some("the time of the day must be 0:00 to 23:59")
        } else if self.description.trim().is_empty() {
            Some("the description is empty")
        } else {
            self.job.problem()
        }
    }
}

/// All schedules of the project.
#[derive(Clone, Debug, Default)]
pub(crate) struct All {
    pub(crate) list: Vec<Schedule>,
}

impl All {
    /// `hooks` comes from a command, a read or a round.
    pub(crate) fn of(hooks: &Hooks) -> Result<Self, CommandError> {
        SCHEDULES.run(hooks, &(), Self::default())
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Schedule> {
        self.list.iter().find(|one| one.name() == name)
    }

    /// Before the start, so that nobody waits for a job that never comes.
    pub(crate) fn check(&self, jobs: &[JobKind]) -> Result<(), String> {
        for (position, one) in self.list.iter().enumerate() {
            let name = one.name();
            let problem = if !jobs.iter().any(|job| job.name() == name) {
                Some("no module of the project lists this job")
            } else if self.list[..position]
                .iter()
                .any(|other| other.name() == name)
            {
                Some("it is added twice")
            } else {
                one.problem()
            };
            if let Some(problem) = problem {
                return Err(format!("the schedule of the job \"{name}\": {problem}"));
            }
        }
        Ok(())
    }
}
