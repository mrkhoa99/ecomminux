# Feature Specification: Scheduled jobs

**Feature Branch**: `073-scheduled-jobs`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer chose the features and asked for this work

**Map code**: F14. **Needs**: F8 (background worker), F25 (audit as a module)

**Input**: User description: "build the scheduled jobs module", with a log of past runs, a log file, "run now", times that staff can change, and a failed job that never waits longer than until its next planned time.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Work at a fixed time (Priority: P1)

A developer writes a module that sends a report every night, and says when. The shop has three workers, and there is one report. The platform uses the same way to remove every night what is too old.

**Why this priority**: it is what the spec is for. Until now, some records of a shop grow for ever.

**Independent Test**: let 20 workers look at the same schedule at the same moment, and count the jobs.

**Acceptance Scenarios**:

1. **Given** a schedule whose time has come, **When** many workers look at it, **Then** the job is added once.
2. **Given** a shop that was off for three days, **When** it starts again, **Then** a daily job runs once, and not three times.
3. **Given** a job that still runs when its next time comes, **When** the workers look, **Then** no second one is added.
4. **Given** a job that failed and waits for its next attempt, **When** its next time comes, **Then** it is tried at once.
5. **Given** old and new records of each kind, **When** the night comes, **Then** the old ones are gone, and the new ones are there.

---

### User Story 2 - Staff see what ran (Priority: P1)

A staff member wants to know whether the clean-up of last night worked. They see each run: when it began and ended, how often it was tried, and why it failed.

**Why this priority**: a job that fails silently every night is noticed only when it is too late.

**Independent Test**: let jobs end in every way, and read the log.

**Acceptance Scenarios**:

1. **Given** a job that fails twice and then works, **When** staff read the log, **Then** it is one run with 3 attempts that is done, with its times.
2. **Given** a job that failed for good, **When** staff read the log, **Then** the reason is there, and the job is not left in the table of jobs.
3. **Given** runs older than 30 days, also of a module that is gone, **When** the night comes, **Then** they are removed from the table.
4. **Given** a file for the log, **When** jobs run and the program starts again, **Then** all their lines are in this one file, also the old ones.

---

### User Story 3 - Staff decide when (Priority: P2)

A shop in Paris is busy at 2:10 in UTC. Staff set the time zone of the shop and another time. After a repair, they start a job at once and do not wait for the night.

**Why this priority**: the usual times work for most shops.

**Independent Test**: change each value over HTTP, and look at the next time.

**Acceptance Scenarios**:

1. **Given** a daily job at 2:30 in Paris, **When** the clock changes in spring or autumn, **Then** it still runs exactly once on that day.
2. **Given** a job that is switched off, **When** its time comes, **Then** nothing happens, and what was missed is not done later.
3. **Given** a job that already runs, **When** staff start it, **Then** they are told so, and no second one is added.

### Edge Cases

- A worker is killed in the middle of a run: another one takes the job, and it stays one run.
- A schedule that is wrong, or whose job no module lists: the shop does not start, and says which one it is.
- Another version of the program has another time: it counts from the next look. A time that staff have set stays.
- A module is taken out of the project: its schedule does nothing any more.
- Somebody names a time zone that does not exist: it is refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to add schedules: a job, and either a time that repeats, of at least one minute, or a time of the day. A wrong one MUST stop the start with its name and the reason.
- **FR-002**: When the time has come, the job MUST be added once within 15 seconds, with any number of workers. Times that were missed MUST NOT be done one by one.
- **FR-003**: There MUST be at most one unfinished run of a schedule. If it waits for its next attempt when its next time comes, it MUST be tried at once.
- **FR-004**: Each run MUST be in a log with its state, planned time, begin, end, attempts and the reason of the last failure. The state MUST be saved together with the job, so that they never differ.
- **FR-005**: A run that failed for good MUST stay in the log, and its job MUST NOT stay in the table of jobs. Jobs without a schedule are kept as before, until an operator looks at them.
- **FR-006**: Runs MUST be removed from the table 30 days after their planned time.
- **FR-007**: Staff with the permission MUST be able to switch a schedule on or off, to set another time for a daily one, and to start one now. Each of these MUST be in the change log.
- **FR-008**: Times of the day MUST be in the time zone of the shop, which staff can set and which is UTC at first. A daily job MUST run exactly once on every day.
- **FR-009**: Every night, the platform MUST remove retry keys after 1 day, changes after 7 days, audit entries after 1 year, and files that nothing has used for a day.
- **FR-010**: The operator MUST be able to have one file with every log line of the scheduled jobs and nothing else. The platform MUST NOT remove anything from it. (Changed by [spec 086](../086-schedule-log-backup/spec.md): one file for each month, and a file goes when its backup was checked.)

### Key Entities

- **Schedule**: a job, and when it is added. The module has the usual values, and staff can have others.
- **Run**: one time that a schedule added its job, with all of its attempts.
- **Time zone**: one for the shop.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 10 rounds with 20 workers at the same moment, each round adds exactly one job.
- **SC-002**: A job of every minute, whose service was away for an hour, runs again within 75 seconds after it is back.
- **SC-003**: With one million runs in the log, staff see the newest page in less than 50 milliseconds.

## Assumptions

- Schedules are in the code. Staff choose only the time of a daily one, because a wrong interval can stop a shop.
- There are no cron expressions: "daily at 2:30" and "every 15 minutes" are easier to read and to check.
- Audit entries older than a year are removed and not saved elsewhere. A shop that must keep them switches this schedule off.
- A schedule that is switched off can still be started by hand.
