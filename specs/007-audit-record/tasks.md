# Tasks: Audit Record

**Input**: Design documents from `specs/007-audit-record/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 [P] Add the tables and indexes in `framework/kernel/migrations/kernel/0004_audit.sql`, with the rules in `data-model.md` for `audit.staff_id`, `audit.missing` and `audit.changes`
- [X] T002 [P] Add `humantime` to `Cargo.toml` and `framework/cli/Cargo.toml`, and tokio's `rt` feature to `framework/kernel/Cargo.toml`

## Phase 2: User Story 1 - See who did what (P1)

**Goal**: every saved command has one entry, saved with its changes.

**Independent Test**: run commands as every kind of caller, and compare the entries with what was done.

- [X] T003 [US1] Write the change log and the entry in one statement in `framework/kernel/src/command/tx.rs`, for the outer command only
- [X] T004 [US1] Add the public types, `READ_AUDIT` and reading by entry in `framework/kernel/src/audit/mod.rs` and `framework/kernel/src/audit/read.rs`, and declare the permission in `framework/kernel/src/access/mod.rs`
- [X] T005 [US1] Test every kind of caller, nested commands, commands that change nothing and a command with 100,000 records in `framework/kernel/tests/audit.rs`

## Phase 3: User Story 2 - See what was refused or failed (P1)

**Goal**: refused, failed and repeated commands have entries, and a lost connection never gives a false one.

**Independent Test**: run commands that are refused, fail or are sent twice, and read the entries.

- [X] T006 [US2] Write the entry of a failed command in `framework/kernel/src/audit/write.rs`, as its own task with a limit of 1 second, and call it from `framework/kernel/src/command/database.rs`
- [X] T007 [US2] Use the ID of the lost attempt for `unknown_result` in `framework/kernel/src/command/database.rs`, and mark repeats in `framework/kernel/src/command/once.rs`
- [X] T008 [US2] Name the caller in the log line of every command in `framework/kernel/src/command/database.rs`, and log a wrong key in `framework/kernel/src/access/key.rs`
- [X] T009 [US2] Test every kind of result, repeats, visitors, a caller that disconnects, and connections cut during `COMMIT` in `framework/kernel/tests/audit.rs`
- [X] T010 [US2] Test 1,000 commands through two real programs that are killed, and compare changes with entries, in `tests/start/tests/command.rs`
- [X] T011 [US2] Test the log lines, a refused entry of a failed command, and secret input texts in `framework/kernel/tests/audit_log.rs`

## Phase 4: User Story 3 - Search and trust the record (P2)

**Goal**: entries can be found by those who may, and nobody can remove a chosen one.

**Independent Test**: fill the record, search it as different callers, and compare with a simple model.

- [X] T012 [US3] Add all filters and pages, and `audit_changes`, in `framework/kernel/src/audit/read.rs`
- [X] T013 [US3] Add `remove_old_audit` in `framework/kernel/src/audit/keep.rs`
- [X] T014 [US3] Test filters, pages while entries arrive, the permission, clean-up while commands run, and that no command changes an earlier entry in `framework/kernel/tests/audit.rs`
- [X] T015 [US3] Add `audit` in `framework/cli/src/`, and test it in `tests/start/tests/start.rs`

## Phase 5: Finish

- [X] T016 [P] Write `docs/guides/read-the-audit-record.md`, and update the other guides and `README.md`
- [X] T017 Run every step of `specs/007-audit-record/quickstart.md`, measure SC-003 and SC-004 with the finished code, and write the results in `specs/007-audit-record/research.md`
- [X] T018 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T019 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then story 1. Stories 2 and 3 need the table and the reading from story 1, but not each other. T016
can be done beside the other tasks of its phase. Story 1 alone is already useful.
