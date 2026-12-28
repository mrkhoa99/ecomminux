# Research: Scheduled jobs

## Once, with many workers

**Decision**: one statement moves the next time and adds the job. It works only while the time is in the past.

**Rationale**: a second worker waits for the row, and then finds a time in the future. No worker has to be the leader, so none can be missing.

**Refused**: one worker as the leader. When it is killed, the others need time to notice it.

**Refused**: a program such as `cron` that calls the command line. Every operator would have to set it up, and on one machine only.

## A usual job

**Decision**: the schedule only adds a job. Workers run it like all others.

**Rationale**: repeating after an error, crashes, limits and the list for operators exist already.

## The next time

**Decision**: it is calculated from midnight in UTC, and not from the last time.

**Rationale**: it never drifts, and an operator can foresee it. After three days without a worker, it is in the future at once, so the job is added once.

## The clean-up

**Decision**: four jobs from 2:10 to 2:40 in UTC, for retry keys, changes, audit entries and files.

**Rationale**: the functions exist since F4, F5, F7 and F17. Four jobs instead of one, so that a storage for files that does not answer does not keep the others from working.
At different times, so that they do not make the database slow together.

A retry key now lives for 1 to 2 days instead of for ever. The rule was always "at least one day".
