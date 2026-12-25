# Tasks: Commands

**Input**: Design documents from `specs/003-commands/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 Add `tokio` time limits to `framework/kernel/Cargo.toml`, and export `command` from `framework/kernel/src/lib.rs`

## Phase 2: Foundation

- [X] T002 [P] Add `Problems` in `framework/kernel/src/command/problems.rs`, with tests
- [X] T003 [P] Add `CommandError`, and turn sqlx errors into its kinds without personal data, in `framework/kernel/src/command/error.rs`, as in the Errors section of `data-model.md`, with tests

## Phase 3: User Story 1 - Save everything or nothing (P1)

**Goal**: a command saves all of its changes or none, and says which.

**Independent Test**: commands that fail at a random point, then a look at the data.

- [X] T004 [P] [US1] Test input checks, failures, 1,000 random failures and kills, ignored errors, a lost connection while saving, and the record in `framework/kernel/tests/command.rs`
- [X] T005 [P] [US1] Test a real program that is killed during a command in `tests/start/tests/command.rs`
- [X] T006 [US1] Add the `Command` trait in `framework/kernel/src/command/mod.rs`, as in `contracts/command.md`
- [X] T007 [US1] Add `Tx` in `framework/kernel/src/command/tx.rs`
- [X] T008 [US1] Add `Database`, with the check before saving, the time limit, the record and the read-only pool, in `framework/kernel/src/command/database.rs`

## Phase 4: User Story 2 - Join commands from several modules (P1)

**Goal**: commands of two modules succeed or fail as one.

**Independent Test**: commands of two sample modules, with a failure in each place.

- [X] T009 [P] [US2] Test nested commands and an ignored nested failure in `framework/kernel/tests/command.rs`
- [X] T010 [US2] Add `Tx::run` in `framework/kernel/src/command/tx.rs`

## Phase 5: User Story 3 - Handle two changes at once (P2)

**Goal**: no edit is lost silently.

**Independent Test**: simultaneous edits of one version.

- [X] T011 [P] [US3] Test 1,000 pairs of edits, a deadlock and time limits in `framework/kernel/tests/command.rs`
- [X] T012 [P] [US3] Add `Version` in `framework/kernel/src/command/version.rs`, as in the Record versions section of `data-model.md`
- [X] T013 [US3] Try again after temporary conflicts in `framework/kernel/src/command/database.rs`

## Phase 6: Finish

- [X] T014 [P] Add a sample command with a test in `examples/hello/src/people.rs`
- [X] T015 [P] Write the guide in `docs/guides/write-a-command.md`, and follow it exactly once
- [X] T016 Run every step of `specs/003-commands/quickstart.md`
- [X] T017 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T018 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then foundation, then the stories. Stories 2 and 3 use `Database` and `Tx` from story 1.
