//! Adds jobs at a fixed time, and keeps a log of them. Staff can switch each one off, change its time or start it. It also
//! removes every night what is too old. Other modules use only [`api`].

pub mod api;
mod clean;
mod day;
mod declare;
mod log;
mod look;
mod manage;
mod start;
mod zone;

use std::sync::Arc;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::{Hook, Place};
use ecomminux_kernel::job::{JobFollower, JobKind};
use ecomminux_kernel::{Migrator, Module, Registry, Round};

use declare::All;

/// The module, for the list in `main`.
pub struct Schedules;

impl Module for Schedules {
    fn name(&self) -> &'static str {
        "schedule"
    }
    /// For the clean-up of old entries.
    fn needs(&self) -> &'static [&'static str] {
        &["audit"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::read(
                "/schedules",
                "Lists the jobs that run at a fixed time, and when they run next",
                view,
                manage::list,
            ),
            Endpoint::command::<api::SetSchedule>(
                Method::Put,
                "/schedules/{name}",
                "Switches a scheduled job on or off, and sets its time",
            ),
            Endpoint::command::<api::RunNow>(
                Method::Post,
                "/schedules/{name}/run",
                "Starts a scheduled job now",
            ),
            Endpoint::list(
                "/runs",
                "Lists when scheduled jobs have run, and how it went",
                view,
                log::list,
            ),
            Endpoint::read(
                "/time-zone",
                "Shows the time zone of the scheduled jobs",
                view,
                zone::show,
            ),
            Endpoint::command::<api::SetTimeZone>(
                Method::Put,
                "/time-zone",
                "Sets the time zone of the scheduled jobs",
            ),
        ]
    }
    fn places(&self) -> Vec<Place> {
        vec![declare::SCHEDULES.into()]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![api::add_schedules(clean::schedules())]
    }
    fn jobs(&self) -> Vec<JobKind> {
        clean::jobs()
    }
    fn follower_of_jobs(&self) -> Option<Arc<dyn JobFollower>> {
        Some(Arc::new(log::Log))
    }
    fn rounds(&self) -> Vec<Round> {
        vec![Round::new("schedule.look", look::EVERY, look::look)]
    }
    fn check(&self, registry: &Registry) -> Result<(), String> {
        All::of(registry.hooks())
            .map_err(|error| error.to_string())?
            .check(registry.jobs())
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
