//! The time zone of the shop.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{ChangedSchedule, EDIT, TIME_ZONE};
use crate::declare::{All, Schedule};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Shown {
    name: String,
    version: Version,
}

pub(crate) async fn show(read: Read<NoInput>) -> Result<Shown, CommandError> {
    let sql = "SELECT name, version FROM schedule.time_zone";
    let found = sqlx::query_as(sql).fetch_one(read.database.read());
    let (name, version) = found.await?;
    Ok(Shown { name, version })
}

/// All times of the day are then in this zone.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetTimeZone {
    /// Such as `Europe/Paris`.
    pub name: String,
    pub version: Version,
}

impl Command for SetTimeZone {
    const NAME: &'static str = "schedule.set_time_zone";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedSchedule;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedSchedule, CommandError> {
        let sql = "SELECT id, name, version FROM schedule.time_zone FOR UPDATE";
        let (id, old, version): (i64, String, Version) =
            sqlx::query_as(sql).fetch_one(tx.db()).await?;
        self.version.check(version)?;
        if old == self.name {
            tx.nothing_to_record();
            return Ok(ChangedSchedule { version });
        }
        let sql = "SELECT EXISTS (SELECT FROM pg_timezone_names WHERE name = $1)";
        let known = sqlx::query_scalar(sql).bind(&self.name).fetch_one(tx.db());
        let known = known.await?;
        let mut problems = Problems::default();
        let message = "Enter a time zone, such as Europe/Paris";
        problems.check(known, "name", "unknown", message);
        problems.into_result()?;
        let sql =
            "UPDATE schedule.time_zone SET name = $1, version = version + 1 RETURNING version";
        let version = sqlx::query_scalar(sql).bind(&self.name).fetch_one(tx.db());
        let version = version.await?;
        // A row with another rule is calculated again by the next worker that looks.
        let all = All::of(tx.hooks())?;
        let daily = all.list.iter().filter_map(|one| {
            let time = one.usual_time()?;
            Some((one, time))
        });
        let (daily, times): (Vec<&Schedule>, Vec<_>) = daily.unzip();
        let names: Vec<_> = daily.iter().map(|one| one.name()).collect();
        let rules: Vec<_> = daily.iter().map(|one| one.rule()).collect();
        let sql = "UPDATE schedule.schedule known
             SET next_at = schedule.next_time(86400, coalesce(own_time, wanted.time::time))
             FROM unnest($1::text[], $2::text[], $3::text[]) AS wanted (name, rule, time)
             WHERE known.name = wanted.name AND known.rule = wanted.rule";
        let move_all = sqlx::query(sql).bind(names).bind(rules).bind(times);
        move_all.execute(tx.db()).await?;
        tx.record(TIME_ZONE, id, "changed");
        Ok(ChangedSchedule { version })
    }
}
