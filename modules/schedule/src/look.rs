//! Workers look whether the time has come.

use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::FOLLOWED;

use crate::api::EDIT;
use crate::declare::{All, Schedule};
use crate::start::{Begun, begin_run};

pub(crate) const EVERY: Duration = Duration::from_secs(10);

const LOOK: Caller = Caller::system("schedule");

/// Any number of workers can do this at the same time. It only reads, unless there is something to do.
pub(crate) async fn look(database: Database) -> Result<(), CommandError> {
    let all = All::of(database.hooks())?;
    let names: Vec<_> = all.list.iter().map(Schedule::name).collect();
    let rules: Vec<_> = all.list.iter().map(Schedule::rule).collect();
    let sql = "SELECT name, known.rule IS NOT DISTINCT FROM wanted.rule
         FROM unnest($1::text[], $2::text[]) AS wanted (name, rule)
         LEFT JOIN schedule.schedule known USING (name)
         WHERE known.rule IS DISTINCT FROM wanted.rule OR (enabled AND next_at <= now())";
    let found = sqlx::query_as(sql).bind(names).bind(rules);
    let found: Vec<(String, bool)> = found.fetch_all(database.read()).await?;
    let mut result = Ok(());
    for (name, is_due) in found {
        let Some(schedule) = all.find(&name) else {
            continue;
        };
        let done = if is_due {
            database.execute(&LOOK, &AddJob(schedule)).await
        } else {
            database.execute(&LOOK, &Remember(schedule)).await
        };
        // One that fails must not keep the others from running.
        result = result.and(done);
    }
    result
}

/// Saves a new schedule, or another rule of the code. The first job comes at the next time, and not at once.
pub(crate) struct Remember<'a>(pub(crate) &'a Schedule);

impl Command for Remember<'_> {
    const NAME: &'static str = "schedule.remember";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        // Otherwise somebody could change the time zone in between, and would not see the new row.
        sqlx::query("SELECT FROM schedule.time_zone FOR SHARE")
            .execute(tx.db())
            .await?;
        let remember = sqlx::query(
            "INSERT INTO schedule.schedule AS known (name, rule, next_at)
             VALUES ($1, $2, schedule.next_time($3, $4::text::time))
             ON CONFLICT (name) DO UPDATE SET rule = excluded.rule, next_at = schedule.next_time($3,
                 CASE WHEN $4 IS NOT NULL THEN coalesce(known.own_time, $4::text::time) END)
             WHERE known.rule <> excluded.rule",
        );
        let remember = remember.bind(self.0.name()).bind(self.0.rule());
        let remember = remember.bind(self.0.seconds()).bind(self.0.usual_time());
        remember.execute(tx.db()).await?;
        Ok(())
    }
}

/// The new time, the job and its row in the log are saved together.
struct AddJob<'a>(&'a Schedule);

impl Command for AddJob<'_> {
    const NAME: &'static str = "schedule.add_job";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        // A second worker waits for the row, and then finds a time that has not come yet.
        let find = sqlx::query_as(
            "SELECT id, (extract(epoch FROM next_at) * 1000000)::bigint FROM schedule.schedule
             WHERE name = $1 AND enabled AND next_at <= now() FOR UPDATE",
        );
        let found: Option<(i64, i64)> = find.bind(self.0.name()).fetch_optional(tx.db()).await?;
        let Some((id, planned)) = found else {
            return Ok(());
        };
        let sql = "UPDATE schedule.schedule SET next_at = schedule.next_time($2,
                 CASE WHEN $3 IS NOT NULL THEN coalesce(own_time, $3::text::time) END) WHERE id = $1";
        let next = sqlx::query(sql).bind(id).bind(self.0.seconds());
        next.bind(self.0.usual_time()).execute(tx.db()).await?;
        match begin_run(tx, self.0, Some(planned)).await? {
            Begun::New(_) | Begun::Sooner(_) => {}
            Begun::Running => {
                let job = self.0.name();
                tracing::info!(target: FOLLOWED, job, "not started, because the last run has not ended");
            }
        }
        Ok(())
    }
}
