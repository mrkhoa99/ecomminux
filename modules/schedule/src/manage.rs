//! What staff see and change.

use std::collections::HashMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Read, Time};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, SCHEDULE};
use crate::declare::{All, Schedule};
use crate::log::time;
use crate::look::Remember;
use crate::zone::NoInput;

#[derive(Serialize, JsonSchema)]
pub(crate) struct Listed {
    schedules: Vec<Shown>,
}

#[derive(Serialize, JsonSchema)]
struct Shown {
    /// The kind of the job.
    name: &'static str,
    description: &'static str,
    every_seconds: i64,
    /// The time of the day in the time zone of the shop, if it is once a day.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<String>,
    /// The same, if staff had not chosen another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    usual_at: Option<String>,
    enabled: bool,
    /// `null` if it is disabled, or if no worker has seen it yet.
    next_at: Option<Time>,
    /// `null` if there is none in the log.
    last_run: Option<LastRun>,
    version: Version,
}

#[derive(Serialize, JsonSchema)]
struct LastRun {
    id: i64,
    state: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    name: String,
    enabled: bool,
    own_time: Option<String>,
    next_at: i64,
    version: Version,
    run_id: Option<i64>,
    run_state: Option<String>,
}

pub(crate) async fn list(read: Read<NoInput>) -> Result<Listed, CommandError> {
    let all = All::of(read.database.hooks())?;
    let sql = "SELECT s.name, enabled, to_char(own_time, 'HH24:MI') AS own_time, version,
             (extract(epoch FROM next_at) * 1000000)::bigint AS next_at,
             run.id AS run_id, run.state AS run_state
         FROM schedule.schedule s LEFT JOIN schedule.run ON run.id = s.last_run";
    let rows = sqlx::query_as(sql).fetch_all(read.database.read());
    let rows: Vec<Row> = rows.await?;
    let mut rows: HashMap<_, _> = rows
        .into_iter()
        .map(|row| (row.name.clone(), row))
        .collect();
    let show = |one: &Schedule| {
        let usual_at = one.usual_time();
        let row = rows.remove(one.name());
        // Before the first worker has looked, there is no row.
        let (enabled, own, next, version, last_run) = match row {
            Some(row) => {
                let last = row.run_id.zip(row.run_state);
                let last = last.map(|(id, state)| LastRun { id, state });
                let next = row.enabled.then(|| time(row.next_at));
                (row.enabled, row.own_time, next, row.version, last)
            }
            None => (true, None, None, Version::new(1), None),
        };
        let at = usual_at.clone().map(|usual| own.unwrap_or(usual));
        Shown {
            name: one.name(),
            description: one.description,
            every_seconds: one.seconds(),
            at,
            usual_at,
            enabled,
            next_at: next,
            last_run,
            version,
        }
    };
    Ok(Listed {
        schedules: all.list.iter().map(show).collect(),
    })
}

/// Switches a schedule on or off, and sets the time of a daily one. A job that is already waiting still runs.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetSchedule {
    /// The kind of the job.
    pub name: String,
    pub enabled: bool,
    /// Such as `04:30`. `None` for the usual time.
    pub at: Option<String>,
    pub version: Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedSchedule {
    /// Send it with the next change.
    pub version: Version,
}

/// Is it two digits, a colon and two digits, from 00:00 to 23:59?
fn is_time(text: &str) -> bool {
    let two = |text: &str, most: u8| {
        let digits = text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
        digits && text.parse::<u8>().is_ok_and(|number| number <= most)
    };
    text.split_once(':')
        .is_some_and(|(hour, minute)| two(hour, 23) && two(minute, 59))
}

impl Command for SetSchedule {
    const NAME: &'static str = "schedule.set_schedule";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedSchedule;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedSchedule, CommandError> {
        let all = All::of(tx.hooks())?;
        let found = all.find(&self.name);
        let schedule = found.ok_or(CommandError::NotFound("schedule"))?;
        let usual = schedule.usual_time();
        let mut problems = Problems::default();
        if let Some(at) = &self.at {
            let message = "Only a daily schedule has a time of the day";
            problems.check(usual.is_some(), "at", "not_daily", message);
            let message = "Enter a time from 00:00 to 23:59, such as 04:30";
            problems.check(usual.is_none() || is_time(at), "at", "invalid", message);
        }
        problems.into_result()?;
        tx.run(&Remember(schedule)).await?;
        let find = sqlx::query_as(
            "SELECT id, enabled, to_char(own_time, 'HH24:MI'), version FROM schedule.schedule
             WHERE name = $1 FOR UPDATE",
        );
        let (id, enabled, at, version): (i64, bool, Option<String>, Version) =
            find.bind(&self.name).fetch_one(tx.db()).await?;
        self.version.check(version)?;
        if enabled == self.enabled && at == self.at {
            tx.nothing_to_record();
            return Ok(ChangedSchedule { version });
        }
        // What was missed while it was off is not done later.
        let change = sqlx::query_scalar(
            "UPDATE schedule.schedule SET enabled = $2, own_time = $3::text::time, version = version + 1,
                 next_at = schedule.next_time($4, coalesce($3, $5)::time)
             WHERE id = $1 RETURNING version",
        );
        let change = change.bind(id).bind(self.enabled).bind(&self.at);
        let change = change.bind(schedule.seconds()).bind(usual);
        let version = change.fetch_one(tx.db()).await?;
        if enabled != self.enabled {
            let action = if self.enabled { "enabled" } else { "disabled" };
            tx.record(SCHEDULE, id, action);
        }
        if at != self.at {
            tx.record(SCHEDULE, id, "time_changed");
        }
        Ok(ChangedSchedule { version })
    }
}
