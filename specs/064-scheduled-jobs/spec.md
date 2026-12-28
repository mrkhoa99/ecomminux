# Feature Specification: Scheduled jobs

**Feature Branch**: `064-scheduled-jobs`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F14. **Needs**: F8 (background worker)

**Input**: User description: "A job runs on time, once, however many workers there are."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Work at a fixed time (Priority: P1)

A developer writes a module that sends a report every night. They say when, and the platform does it. The shop has three workers, and there is one report.

**Why this priority**: it is what the spec is for.

**Independent Test**: let 20 workers look at the same schedule at the same moment, and count the jobs.

**Acceptance Scenarios**:

1. **Given** a schedule whose time has come, **When** many workers look at it, **Then** the job is added once.
2. **Given** a new schedule, **When** the shop starts, **Then** the first job comes at the next time, and not at once.
3. **Given** a shop that was off for three days, **When** it starts again, **Then** a daily job runs once, and not three times.
4. **Given** a job that has not ended when its next time comes, **When** the workers look, **Then** no second one is added.
5. **Given** a schedule that is wrong, such as 25:00, **When** the shop starts, **Then** it stops with the name of the module and the reason.

---

### User Story 2 - The platform cleans up by itself (Priority: P1)

The operator does not have to remember anything. What is too old goes away every night.

**Why this priority**: until now, the retry keys and the change log of a shop grow for ever, unless somebody removes old ones.

**Independent Test**: save old and new records of each kind, let the night come, and look at what is left.

**Acceptance Scenarios**:

1. **Given** old and new retry keys, changes, audit entries and unused files, **When** the night comes, **Then** the old ones are gone, and the new ones are there.
2. **Given** a project without files, **When** the night comes, **Then** nothing fails.

### Edge Cases

- All workers are killed when a job was just added: it is there, and the next worker runs it.
- A new version of the program has a shorter time than the old one: it counts from the next start.
- A module is taken out of the project: its schedule does nothing any more.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to list schedules: a job, and either a time that repeats, of at least one minute, or a time of the day in UTC.
- **FR-002**: When the time has come, the job MUST be added once, with any number of workers. This MUST take at most 15 seconds.
- **FR-003**: Times without a worker MUST NOT be done again one by one. The job is added once.
- **FR-004**: No job MUST be added while the last one of the schedule waits or runs.
- **FR-005**: A wrong schedule MUST stop the start, with the module, the job and the reason.
- **FR-006**: Every night, the platform MUST remove retry keys after 1 day, changes after 7 days, audit entries after 1 year, and files that nothing has used for a day.
- **FR-007**: The operator MUST see the next time of each schedule.

### Key Entities

- **Schedule**: a job, and when it is added.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 10 rounds with 20 workers at the same moment, each round adds exactly one job.

## Assumptions

- **Times are in UTC.** A shop can sell in many time zones, and a night with a change to summer time would have an hour twice or not at all.
- Schedules are in the code. Times that staff choose can come later, with the settings (F13).
- A job that fails is tried again as every other job. If it is given up, the next one comes at its next time.
- How long records are kept is fixed for now: the times are those of the specs F4, F5, F7 and F17.
