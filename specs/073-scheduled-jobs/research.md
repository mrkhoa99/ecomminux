# Research: Scheduled jobs

## Once, with many workers

**Decision**: one command moves the next time and adds the job. It works only while the time is in the past.

**Rationale**: a second worker waits for the row, and then finds a time in the future. No worker has to be the leader, so none can be missing.

**Refused**: a program such as `cron` that calls the command line, as in Magento. Every operator would have to set it up, and on one machine only.

## The log

**Decision**: a job can be *followed*. The framework tells one module, in the same transaction, when such a job begins, waits again, ends or is given up.

**Rationale**: the log can never say "running" for a job that has ended, also after a crash.

**Refused**: the log reads the table of jobs. A job that worked is deleted at once, and modules must not read tables of the framework.

**Refused**: one job that runs the others. They would share its limit, its attempts and its places.

**Cost**: if the module fails, no job is taken. This is the same rule as for the audit record: better late than without a trace.

## The log file

**Decision**: one file that the operator chooses, and that is only added to. The framework writes each line of a followed job there, also those that the job writes itself.

**Rationale**: the maintainer wants one file with everything. The table answers "did it work?" for staff, and the file has the whole history for operators.

**Refused**: one file a day, with old ones removed. The maintainer does not want anything to be deleted.

**Not on by itself**: in a container without a volume, the file would be lost, and a folder that cannot be written would stop the start. `compose.yaml` has it.

## A failed job

**Decision**: when the next time comes and the job waits for its next attempt, it is tried at once.

**Rationale**: pauses double up to an hour. A job of every minute would otherwise wait up to 45 minutes after its service is back. A job of every night keeps its pauses.

**Decision**: a followed job that is given up is deleted, and the log keeps the reason for 30 days. Other jobs stay in the table until an operator looks at them.

**Rationale**: a scheduled job comes again by itself, so nothing is lost. A job of every minute would leave more than 100 rows each day. Any other job is work that nobody else will do, such as an email to a customer.

## Time zones

**Decision**: PostgreSQL calculates the next time from the date in the zone of the shop.

**Rationale**: each date has exactly one moment for a time of the day. In spring, 2:30 does not exist and becomes 3:30. In autumn, 2:30 exists twice, and the second one counts.

**Decision**: the time zone is in this module and not a setting, because only the database can tell whether a zone exists. A wrong one would stop all schedules.

## A changed schedule

**Decision**: the row has the rule of the code for which its next time was calculated, such as `daily 02:10`. If the rule is another one, the next time is calculated again.

**Known limit**: during an update, copies with the old and the new rule calculate it in turn. A run can be missed or come twice in this time.

## Audit entries

**Decision**: this module calls `audit::api::remove_old_entries`, and so needs the module `audit`.

**Refused**: `audit` adds the schedule by itself. Then every project with an audit record would need this module.

## Measurements

On 2026-12-29 on a laptop, with a release build, over the API without a network. The log has one million runs of 25 schedules. Each page was read 50 times, and this is the slowest one.

| Page | Result | Goal |
|---|---|---|
| Newest runs | 26 ms the first time | 50 ms |
| Runs of one schedule | 2 ms | 50 ms |
| Failed runs | 2 ms | 50 ms |
| All schedules with their last run | 2 ms | 50 ms |

At first, the list of schedules took 420 ms: for a schedule without a run, PostgreSQL read the whole log. Now each schedule has the ID of its last run.
