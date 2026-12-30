//! What other modules can use. Make a [`Schedule`] for a job, and put [`add_schedules`] in the list of
//! [`Module::hooks`](ecomminux_kernel::Module::hooks).

use std::time::Duration;

use ecomminux_kernel::access::Permission;

pub use crate::day::{NewDay, new_days};
pub use crate::declare::{Schedule, add_schedules};
pub use crate::manage::{ChangedSchedule, SetSchedule};
pub use crate::start::{RunNow, StartedRun};
pub use crate::zone::SetTimeZone;

pub const VIEW: Permission = Permission::new(
    "schedule.view",
    "See what runs at a fixed time, and how it went",
);

pub const EDIT: Permission = Permission::new(
    "schedule.edit",
    "Start what runs at a fixed time, change its time, or switch it off, such as the clean-up of every night",
);

/// The kind in the change log for a schedule. The actions are `enabled`, `disabled`, `time_changed` and `started`.
pub const SCHEDULE: &str = "schedule.schedule";

/// The kind in the change log for the time zone of the shop.
pub const TIME_ZONE: &str = "schedule.time_zone";

/// How long a run stays in the log after its planned time.
pub const KEEP_RUNS: Duration = Duration::from_secs(30 * 24 * 60 * 60);
