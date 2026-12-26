# Tasks: Background worker

**Input**: Design documents from `specs/020-background-worker/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [x] T001 Add the storage in `framework/kernel/migrations/kernel/0007_job.sql`, with the rules of `Job.input`, `Job.state` and `Job.kind` in `data-model.md`
- [x] T002 Let modules list jobs and followers in `framework/kernel/src/module.rs`, and check their names in `framework/kernel/src/registry.rs`

## Phase 2: User Story 1 - Do work after a change (P1)

**Goal**: a job runs soon after its command, exactly once. **Independent Test**: several workers that are killed.

- [x] T003 [US1] Add `Job`, `Work` and `tx.add_job` in `framework/kernel/src/job/mod.rs` (FR-001, FR-003)
- [x] T004 [US1] Take, renew, end and give back jobs in `framework/kernel/src/job/steps.rs` (FR-002, FR-004)
- [x] T005 [US1] Run jobs, each kind with its own places, in `framework/worker/src/jobs.rs` (FR-007, FR-009)
- [x] T006 [US1] Start and stop the worker in `framework/cli/src/lib.rs`
- [x] T007 [US1] Test it in `framework/worker/tests/jobs.rs`, and with killed programs (SC-001) in `tests/start/tests/background.rs`

## Phase 3: User Story 2 - Deal with failures (P1)

**Goal**: failures are repeated or shown. **Independent Test**: jobs that fail in every way.

- [x] T008 [US2] Pauses, limits and giving up in `framework/kernel/src/job/steps.rs` (FR-005, FR-006)
- [x] T009 [US2] Show jobs in `/status` (FR-010), and add `ecomminux jobs list | retry | remove` in `framework/cli/src/`
- [x] T010 [US2] Test it in `framework/worker/tests/jobs.rs` and `tests/start/tests/background.rs`

## Phase 4: User Story 3 - Follow changes all the time (P2)

**Goal**: followers run by themselves. **Independent Test**: a sample follower while workers are killed.

- [x] T011 [US3] Add `Follow` in `framework/kernel/src/change/follow.rs`, and run followers in `framework/worker/src/followers.rs` (FR-008)
- [x] T012 [US3] Test it in `framework/worker/tests/followers.rs`, and with killed programs (SC-004) in `tests/start/tests/background.rs`

## Phase 5: Polish

- [x] T013 Write `docs/guides/work-in-the-background.md`, count its lines (SC-005), and update `docs/guides/follow-changes.md` and `docs/guides/project-structure.md`
- [x] T014 Measure SC-002 and SC-003, and write the results in `specs/020-background-worker/research.md`
- [x] T015 Upgrade a shop from the version before
- [x] T016 Break the code on purpose, and add tests for what is not noticed
- [x] T017 Compare everything with the spec, and update `specs/README.md`

## Dependencies

- Phase 1 before all stories. Story 1 before story 2. Story 3 needs only phase 1 and T006.
