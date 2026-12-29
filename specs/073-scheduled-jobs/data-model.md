# Data model: Scheduled jobs

**`kernel.job.followed`**: whether the module that follows jobs is told about this one.

**`schedule.schedule`**: `id`, `name` (the kind of the job), `rule` (of the code, such as `every 3600`), `own_time` (chosen by staff, or null), `next_at`, `enabled`, `last_run` (its ID in `schedule.run`), `version`.

**`schedule.run`**: `id`, `name`, `job_id`, `state` (`waiting`, `running`, `done`, `failed`), `by_hand`, `planned_at`, `began_at`, `ended_at`, `attempts`, `reason`. At most one unfinished run for each name.

**`schedule.time_zone`**: one row with `name` and `version`.

| What happened to the job | State of the run |
|---|---|
| Added | `waiting` |
| Taken | `running`. `began_at` is set the first time |
| Failed, and will be tried again | `waiting`, with the reason |
| Given back, because the worker stops | `waiting` |
| Ended | `done`. The reason of an earlier attempt stays |
| Given up | `failed`, with the reason |
| Gone without a word, for example after a restored backup | `failed`, at the next time |
