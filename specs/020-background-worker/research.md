# Research: Background worker

## 1. Where jobs are kept

- **Decision**: a table in PostgreSQL. A worker takes rows with `FOR UPDATE SKIP LOCKED`, so workers do not wait for each other.
- **Rationale**: a job must be saved with the change (FR-001), and PostgreSQL is the only required service.
- **Not chosen**: Redis or another queue. The job and the change could then be saved separately, and one could be lost.
- **Not chosen**: a library such as `apalis` or `sqlxmq`. The part that we need is small, and exactly-once saving (FR-003) must work with our own commands.

## 2. How a crash is noticed

- **Decision**: a worker takes a job for 60 seconds and renews this every 20 seconds. If it crashes, the time ends, and the job is free again.
- **Rationale**: it needs no list of workers, and also works if a network breaks without a message.
- A worker that cannot renew in time stops its own work, before another one can take the job.
- **Not chosen**: keep the row locked while the job runs. The transaction would be open for minutes, and the constitution forbids network calls in it.

## 3. How a result counts once

- **Decision**: each time a job is taken, its number of attempts grows. This number and the ID are the proof that a worker still has the job. `finish_with` runs a command and deletes the job in one transaction, and the delete needs this proof. A frozen worker does not have it any more, so its command is not saved.
- This is the same idea as `Reader::finish_with` in F4.

## 4. How a worker hears about a job

- **Decision**: it asks once a second, and at once when a job has ended.
- **Not chosen**: `NOTIFY`. Transactions that use it are saved one after another, see F4, research, section 3.

## 5. When to try again

- **Decision**: 10 attempts. The pauses are 10 seconds, then twice as long each time, and at most one hour. Up to 20% is added at random, so that jobs that failed together do not come back together. The last attempt is about 1.5 hours after the first.
- Invalid input, a missing record and a missing permission will not pass, so the job is given up at once.
- A crash also counts as an attempt.

## 6. Separate connections

- **Decision**: the worker has its own connections to the database. A kind of job has 4 places on each worker, unless it says otherwise.
- **Rationale**: requests and jobs can never take connections from each other (FR-007).

## 7. Results

Measured on 2026-12-26 on a development computer.

| What | Goal | Result |
|---|---|---|
| 10,000 jobs from 10 callers, while 3 real workers were killed 51 times (SC-001) | Every result once | Every result once. 198 jobs were running when their worker was killed |
| A job begins after it was saved (SC-002) | 2 seconds | About 1 second or less |
| All jobs of a crashed worker are done by another one (SC-002) | 90 seconds | 61 seconds |
| Find the next jobs among 100,000 (SC-003) | 10 ms | 0.4 ms. The first version of the query read the whole table and needed 11 ms |
| A command, with an empty table and with 200,000 jobs in it (SC-003) | Not slower | 0.9 and 0.8 ms |
| A follower while workers are killed 51 times (SC-004) | Same result as a new build | Same result |
| Code for a job in the guide (SC-005) | 30 lines | 23 lines. The command that saves its result has 21 more |

- A worker does about 1,000 small jobs per second. On the same computer, commands then take 1.6 ms instead of 0.9 ms. A
  large shop gives workers their own computer.
- **Deliberate breaks**: 31 places were broken on purpose. The tests noticed 28 at first, and all 31 after more tests.
