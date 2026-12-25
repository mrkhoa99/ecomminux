# Tasks: Change Log

**Input**: Design documents from `specs/004-change-log/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 Add the kernel's own storage in `framework/kernel/migrations/kernel/0001_change_log.sql` and `framework/kernel/build.rs`, as in `data-model.md`
- [X] T002 Set it up before every module in `framework/kernel/src/setup.rs`, and reserve the name `kernel` in `framework/kernel/src/registry.rs`

## Phase 2: User Story 1 - Record what changed (P1)

**Goal**: a change and its entry are saved together, and a forgotten entry stops the command.

**Independent Test**: commands that succeed, fail and are killed, then a look at the log.

- [X] T003 [P] [US1] Test success, failure, nesting and a forgotten call in `framework/kernel/tests/change.rs`, and entries in the 1,000 random failures in `framework/kernel/tests/command.rs`
- [X] T004 [US1] Add `record`, `nothing_to_record` and the check in `framework/kernel/src/command/tx.rs`
- [X] T005 [US1] Make every existing command say what it changed: `framework/kernel/tests/`, `tests/start/src/main.rs`, `examples/hello/src/people.rs`

## Phase 3: User Story 2 - Follow every change (P1)

**Goal**: a reader receives every change, in order, after any crash.

**Independent Test**: 20 writers and a reader that is killed again and again.

- [X] T006 [P] [US2] Test slow commands, order, repeats, copies, kinds, 10,000 changes with kills, and 100,000 waiting entries in `framework/kernel/tests/change.rs`
- [X] T007 [US2] Add `Reader` with `next`, `finish` and `finish_with` in `framework/kernel/src/change/reader.rs`

## Phase 4: User Story 3 - Keep the log healthy (P2)

**Goal**: the log does not grow forever, and a gap is never silent.

**Independent Test**: remove entries that a reader has not finished.

- [X] T008 [P] [US3] Test removal, rebuilds and another server in `framework/kernel/tests/change.rs`
- [X] T009 [US3] Add the rebuild in `framework/kernel/src/change/reader.rs`, and removal and the report in `framework/kernel/src/change/keep.rs`
- [X] T010 [US3] Notice another server in `framework/kernel/src/setup.rs`
- [X] T011 [US3] Show readers in `/status` in `framework/cli/src/ops.rs`, with a test in `tests/start/tests/start.rs`

## Phase 5: Finish

- [X] T012 [P] Write `docs/guides/follow-changes.md`, update `write-a-command.md`, and try the code of both
- [X] T013 Run every step of `specs/004-change-log/quickstart.md`
- [X] T014 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T015 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then the stories in order. Story 3 uses `Reader` from story 2.
