//! Local days for jobs. The schedule has only one time zone, so a job that needs the midnight of each channel runs every hour and asks
//! here which channels have a new day.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Time, TimeZone};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::Job;

use crate::api::EDIT;

const CALLER: Caller = Caller::system("schedule");

/// A channel where a new day has begun. Days are texts such as `2026-12-31`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewDay {
    pub channel: i64,
    pub day: String,
    /// The last one that was done. It is older than yesterday if no worker ran for some days, or if the job has failed.
    pub last: String,
    job: &'static str,
}

/// The channels where the day of the job is not done yet, in the order of `channels`. A channel that the job sees for the first time
/// begins with its next day.
pub async fn new_days<J: Job>(
    database: &Database,
    channels: &[(i64, TimeZone)],
) -> Result<Vec<NewDay>, CommandError> {
    let find = FindDays {
        job: J::NAME,
        channels,
    };
    database.execute(&CALLER, &find).await
}

impl NewDay {
    /// Call it first in the command that does the work of this day. `false` means that somebody else has done it, so do nothing. Both
    /// are saved together, so after an error the day comes again.
    pub async fn done(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        // A second worker waits here for the first one.
        let sql = "UPDATE schedule.local_day SET day = $3::text::date
             WHERE job = $1 AND channel_id = $2 AND day < $3::text::date";
        let done = sqlx::query(sql).bind(self.job).bind(self.channel);
        let done = done.bind(&self.day).execute(tx.db()).await?;
        Ok(done.rows_affected() == 1)
    }
}

/// Also right if the clock goes back over midnight, or if the channel gets a time zone where it is still yesterday.
fn is_new(day: &str, last: &str) -> bool {
    day > last
}

struct FindDays<'a> {
    job: &'static str,
    channels: &'a [(i64, TimeZone)],
}

impl Command for FindDays<'_> {
    const NAME: &'static str = "schedule.find_days";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Vec<NewDay>;

    async fn run(&self, tx: &mut Tx) -> Result<Vec<NewDay>, CommandError> {
        tx.nothing_to_record();
        // The clock of the database, because each worker can have its own.
        let sql = "SELECT (extract(epoch FROM clock_timestamp()) * 1000000)::bigint";
        let now: i64 = sqlx::query_scalar(sql).fetch_one(tx.db()).await?;
        let now = Time(SystemTime::UNIX_EPOCH + Duration::from_micros(now.unsigned_abs()));
        let ids: Vec<_> = self.channels.iter().map(|(id, _)| *id).collect();
        let today = self.channels.iter().map(|(_, zone)| now.local(zone));
        let today: Vec<_> = today.map(|time| time.day().to_owned()).collect();
        let sql = "INSERT INTO schedule.local_day (job, channel_id, day)
             SELECT $1, id, day::date FROM unnest($2::bigint[], $3::text[]) AS new (id, day)
             ON CONFLICT DO NOTHING";
        let add = sqlx::query(sql).bind(self.job).bind(&ids).bind(&today);
        add.execute(tx.db()).await?;
        let sql = "SELECT channel_id, to_char(day, 'YYYY-MM-DD') FROM schedule.local_day
             WHERE job = $1 AND channel_id = ANY ($2)";
        let known = sqlx::query_as(sql).bind(self.job).bind(&ids);
        let mut known: HashMap<i64, String> = known.fetch_all(tx.db()).await?.into_iter().collect();
        let days = ids.into_iter().zip(today).filter_map(|(channel, day)| {
            let last = known.remove(&channel)?;
            is_new(&day, &last).then_some(NewDay {
                channel,
                day,
                last,
                job: self.job,
            })
        });
        Ok(days.collect())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use super::*;

    /// A job that runs each hour for two years, also over all changes of the clock.
    #[test]
    fn each_day_comes_once() {
        // In Havana, the clock goes back from 1:00 to 0:00, and in Santiago from 0:00 to the day before.
        for zone in [
            "UTC",
            "Europe/Paris",
            "Asia/Tokyo",
            "Asia/Kolkata",
            "America/New_York",
            "America/Havana",
            "America/Santiago",
            "Australia/Lord_Howe",
            "Pacific/Kiritimati",
            "Pacific/Pago_Pago",
        ] {
            let zone = TimeZone::find(zone).unwrap();
            // 1 January 2026
            let begin = SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600);
            let day = |hour: u64| {
                let time = Time(begin + Duration::from_secs(hour * 3600));
                (time, time.local(&zone).day().to_owned())
            };
            let mut last = day(0).1;
            let mut days = 0;
            for hour in 1..=730 * 24 {
                let (time, today) = day(hour);
                if is_new(&today, &last) {
                    // It is just after midnight, or one hour later if this hour does not exist.
                    let local = time.local(&zone);
                    let hour = &local.as_str()[11..13];
                    assert!(hour == "00" || hour == "01", "{today} {hour}");
                    (last, days) = (today, days + 1);
                }
            }
            assert_eq!(days, 730, "{}", zone.name());
        }
    }
}
