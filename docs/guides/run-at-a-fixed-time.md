# Run at a fixed time

This guide shows how to run a job every night or every few minutes, and how staff look after it. First read
[Work in the background](work-in-the-background.md): the job itself is the same.

## Add a schedule

List the job in `jobs` of the module, and add a schedule for it:

```rust
use schedule::api::{Schedule, add_schedules};

fn hooks(&self) -> Vec<Hook> {
    vec![add_schedules(vec![
        Schedule::daily(4, 30, &SendReport, "Sends the report"),
        Schedule::every(Duration::from_secs(5 * 60), &AskStock, "Asks the warehouse for the stock"),
    ])]
}
```

The project needs the module `schedule`, and `audit`, which it uses.

- **`daily` is in the time zone of the shop,** which is UTC at first. `every` counts from midnight in UTC. The shortest time is one
  minute.
- It runs **once**, however many copies of the program there are, and begins about 10 seconds after its time at the latest,
  if a worker has a free place.
- If no worker ran for three days, a daily job runs once, and not three times.
- If the last run has not ended, no second one is added.
- **After an error, it is tried again** with growing pauses, but never later than at its next time. After the last attempt, the
  run has failed, and the next one comes as usual.
- **It can run twice,** for example after a crash. So make it safe to repeat.
- A new schedule begins at its next time, and not when the shop starts.

You do not need a schedule for something that follows a change, such as a search index. [Follow changes](follow-changes.md) is
faster, and does nothing while nothing changes.

## At midnight in each time zone

The schedule has one time zone, also in a shop with [channels in Paris and Tokyo](show-times.md). A job that needs the midnight of each channel runs **every
hour**, and asks which channels have a new day:

```rust
use catalog::api::channel_time_zones;
use schedule::api::new_days;

async fn run(&self, work: &Work) -> Result<(), CommandError> {
    let database = work.database();
    let channels = channel_time_zones(database.read()).await?;
    let mut result = Ok(());
    for day in new_days::<Self>(database, &channels).await? {
        let done = database.execute(&work.caller(), &DoTheDay { day }).await;
        // A channel that fails must not stop the others.
        result = result.and(done);
    }
    result
}
```

The command of a day marks it first, in the same transaction as its work:

```rust
async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
    if !self.day.done(tx).await? {
        tx.nothing_to_record();
        return Ok(()); // Another worker was faster.
    }
    // The work
}
```

- **Each day comes once,** also when the clock changes. After an error, it comes again.
- If no worker ran for three days, only the newest day comes. `day.last` says which one was done before, for a job that needs the days in between.
- A channel that the job sees for the first time begins with its next day.
- India and some others are half an hour apart from the full hour, so there the job begins at 0:30. Run it every 15 minutes if this is too late.
- An email or a request to another service cannot be taken back. [Add a job](work-in-the-background.md) for it in the command.

**You do not need this for a report.** Run it once, and put each order into the day of its `created_at_local`. Prices and promotions do not need it either, because they begin at an exact moment.

## For staff

Reading needs the permission `schedule.view`, and everything else `schedule.edit`.

```bash
# What is there, when it comes next, and how the last run went
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/schedule/schedules

# What has failed in the last 30 days, and why
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/schedule/runs?state=failed"

# Another time. Without "at", the usual one counts again
curl -X PUT http://127.0.0.1:4000/v1/admin/schedule/schedules/schedule.remove_old_changes \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" \
  -d '{"enabled": true, "at": "03:15", "version": "1"}'

# Now
curl -X POST http://127.0.0.1:4000/v1/admin/schedule/schedules/schedule.remove_old_changes/run \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" -d '{}'

# The time zone of the shop
curl -X PUT http://127.0.0.1:4000/v1/admin/schedule/time-zone \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" \
  -d '{"name": "Europe/Paris", "version": "1"}'
```

When the clock changes, a daily job still runs once on that day. All answers are in the
[contract](../../specs/073-scheduled-jobs/contracts/http.md).

## Two logs

- **For staff:** the list of runs above. A run is removed after 30 days.
- **For operators:** [files](read-the-log.md#have-the-scheduled-jobs-in-files) with every line of all scheduled jobs, one for each month. They are
  backed up like the other logs.

A scheduled job that has failed is not in `ecomminux jobs list`, because it comes again by itself. Look at the runs instead.

## What the platform removes every night

| Usual time | Name | Removes |
|---|---|---|
| 2:10 | `schedule.remove_old_requests` | Retry keys after 1 day |
| 2:20 | `schedule.remove_old_changes` | Changes after 7 days. An index or follower that is further behind is built again |
| 2:30 | `schedule.remove_old_audit` | [Audit entries](read-the-audit-record.md) after 1 year |
| 2:40 | `schedule.remove_unused_files` | [Files](store-files.md) that nothing has used for a day |
| 2:50 | `schedule.remove_old_runs` | Runs from the list for staff after 30 days |
| 3:00 | `import.remove_old` | [Imports](import-in-the-background.md) after 30 days |

If you must keep something for longer, switch its schedule off before the first night with this version.
