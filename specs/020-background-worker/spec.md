# Feature Specification: Background worker

**Feature Branch**: `020-background-worker`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: F8. **Needs**: F4 (change log)

**Input**: User description: "A job interrupted by a crash is finished by another worker."

## User Scenarios & Testing *(mandatory)*

Some work takes too long for a request, or can fail for reasons outside the shop: making small images from a large photo,
fetching an image from another website, or sending an e-mail. Nobody should wait for it, and nobody should lose it.

With this spec, a change in the shop can leave a **job** behind. A **worker** does the job a moment later. The operator
decides how many copies of the program do background work. If one of them crashes, another one finishes its jobs.

Other work follows the shop all the time, such as keeping a search index up to date. F4 gives such a **follower** every
change, but until now nothing runs it. This spec runs followers too.

The users of this spec are module developers and operators.

### User Story 1 - Do work after a change (Priority: P1)

A module saves a photo, and a job makes small copies of it. The staff member gets the answer at once. The copies are
there a few seconds later, even if a server is switched off in between.

**Why this priority**: image sizes (C12) and loading images (C13) need exactly this.

**Independent Test**: a sample module adds jobs. Run several workers, kill them, and compare the results with the jobs.

**Acceptance Scenarios**:

1. **Given** a command that adds a job, **When** the command is saved, **Then** the job runs soon after. **When** the command fails, **Then** there is no job.
2. **Given** a worker that crashes during a job, **When** another worker is running, **Then** it finishes the job.
3. **Given** a job whose result is saved in the shop, **When** workers crash at any moment, **Then** the result is saved exactly once.
4. **Given** a worker with running jobs, **When** the operator stops it, **Then** short jobs are finished, and the others are given back at once.

---

### User Story 2 - Deal with failures (Priority: P1)

Another website is down for ten minutes. The jobs that need it wait and try again. One job has a wrong address and can
never succeed. After some attempts the worker gives up, and the operator sees why.

**Why this priority**: work outside the shop fails every day. Without this, it is either lost or repeated for ever.

**Independent Test**: jobs that fail a few times, always, or by a panic, next to jobs that work.

**Acceptance Scenarios**:

1. **Given** a job that fails, **When** the reason can pass, **Then** it is tried again after a pause that grows with each attempt.
2. **Given** a job that has failed too often, or for a reason that will never pass, **When** the operator asks, **Then** they see the job, the number of attempts and the reason.
3. **Given** a job that was given up, **When** the operator has repaired the cause, **Then** they can let it run again, or remove it.
4. **Given** many jobs of one kind that are slow or fail, **When** jobs of another kind are added, **Then** those run without waiting for them.

---

### User Story 3 - Follow changes all the time (Priority: P2)

A module keeps a list of names for a quick search. It says which changes it needs and how to update the list. The
platform runs it, on one of the workers, for as long as the shop runs.

**Why this priority**: the search index (F16, X1) needs it. The first two stories work without it.

**Independent Test**: a sample module with a follower. Change records while workers are killed, and compare the list.

**Acceptance Scenarios**:

1. **Given** a module with a follower, **When** the program starts for the first time, **Then** the follower builds its result from the existing data, and then follows the changes.
2. **Given** two workers, **When** the one with the follower stops or crashes, **Then** the other one takes over, and no change is missed.
3. **Given** a follower that fails, **When** the cause is gone, **Then** it goes on where it was. Meanwhile, jobs and other followers run as before.

### Edge Cases

- A worker is frozen for some minutes and then goes on: another one has its job by then. The result of the frozen one is not saved.
- A job crashes the program each time: it counts as a failed attempt, so it cannot stop the shop for ever.
- A job never ends: it is stopped after its time limit, and that is a failed attempt.
- The database is away: the worker waits and goes on by itself. No attempts are lost for jobs that had not begun.
- A module is removed from the project, and its jobs are still there: nobody runs them, and the operator sees them.
- A new version of a module cannot read an old job: it is given up, and the operator sees it.
- A command adds a job that no module lists: the command fails, so the developer notices it at the first test.
- No copy of the program does background work: the jobs wait, and the operator sees how many and how long.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A command MUST be able to add jobs. They MUST be saved together with its changes, or not at all.
- **FR-002**: Every job MUST run to its end at least once, or be given up as in FR-006. A job of a crashed worker MUST be taken by another one.
- **FR-003**: A job MUST be able to save its result and its end together, so that the result counts exactly once. For work outside the shop, which can happen twice after a crash, a job MUST have an ID that stays the same in every attempt.
- **FR-004**: Two workers MUST NOT save the result of the same job, also if one was frozen or lost its connection.
- **FR-005**: A failed job MUST be tried again after a pause that grows. Each kind of job MUST have a limit for the time and number of its attempts.
- **FR-006**: A job MUST be given up after its last attempt, or at once if the reason cannot pass. It MUST be kept with the reason until an operator runs it again or removes it.
- **FR-007**: Each kind of job MUST have its own places on each worker, so that one kind cannot hold up another. Background work MUST NOT take the database connections of requests.
- **FR-008**: A module MUST be able to list followers. The platform MUST run each one on exactly one worker at a time, build its result when needed, and go on after a failure.
- **FR-009**: A worker that is stopped MUST take no new work, give its running jobs a short time to end, and give the others back.
- **FR-010**: Operators MUST be able to see, for each kind, how many jobs are waiting, running and given up, and the age of the oldest waiting one. What is shown MUST NOT include the content of a job.

### Key Entities

- **Job**: one piece of work that a command left behind, with its kind and its content, such as the ID of a photo.
- **Kind of job**: what a module can do in the background, and its limits.
- **Worker**: a running copy of the program that does background work.
- **Follower**: work that a module does for every change of some kinds of records.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 10 callers add 10,000 jobs, while 3 workers are killed at least 50 times. At the end, every result is saved exactly once.
- **SC-002**: A job begins within 2 seconds after it was saved, if a place is free. After a crash, another worker begins it within 90 seconds.
- **SC-003**: With 100,000 waiting jobs, a worker needs less than 10 milliseconds to find the next ones, and requests are not slower than without them.
- **SC-004**: While workers are killed 30 times, a follower ends with the same result as a new build from the data.
- **SC-005**: A developer who follows the guide adds a job to a module with less than 30 lines of code.

## Assumptions

- PostgreSQL keeps the jobs, so a small shop needs no other service. Jobs are saved with the change anyway.
- Jobs have no fixed order. Work that needs an order uses a follower.
- A job does its work as the platform itself, and the audit record names the job. The command that adds it has already checked the permission of the caller.
- The content of a job should be IDs and not personal data, because given-up jobs are kept. The guide says so.
- Jobs at a fixed time or every day are F14. Adding a job for later is not included until a module needs it.
- A page in the admin for jobs comes later. Until then, operators use the operator address and the command line.
- A finished job is removed. The log and the audit record show what it did.
- The framework has no jobs of its own. This spec is tested with sample modules, and image sizes (C12) is the first real user.
