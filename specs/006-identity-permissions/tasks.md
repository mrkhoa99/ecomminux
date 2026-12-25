# Tasks: Identity and Permissions

**Input**: Design documents from `specs/006-identity-permissions/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 [P] Add the tables in `framework/kernel/migrations/kernel/0003_access.sql`, as in `data-model.md`
- [X] T002 [P] Add `getrandom` to `Cargo.toml` and `framework/kernel/Cargo.toml`
- [X] T003 [P] Add the permission's name to `NotAllowed`, and add `UnknownCaller`, in `framework/kernel/src/command/error.rs`

## Phase 2: User Story 1 - Allow only what was given (P1)

**Goal**: every command is checked, for every kind of caller.

**Independent Test**: callers with every combination of four permissions, compared with a simple model.

- [X] T004 [US1] Add `Permission`, `Access` and `Caller` in `framework/kernel/src/access/`
- [X] T005 [US1] Add `Module::permissions`, check them in `framework/kernel/src/registry.rs`, and save them in `framework/kernel/src/setup.rs`
- [X] T006 [US1] Add the check and `Database::check` in `framework/kernel/src/access/check.rs`
- [X] T007 [US1] Give `execute`, `execute_once` and `Tx` a caller in `framework/kernel/src/command/`, and use the system for the platform's own work in `framework/kernel/src/change/`
- [X] T008 [US1] Name a caller and a permission in the existing tests, `examples/hello/` and `tests/start/`
- [X] T009 [US1] Test the model, refused commands, retry keys, nested commands and undeclared permissions in `framework/kernel/tests/access.rs`

## Phase 3: User Story 2 - Connect an app or an AI agent (P1)

**Goal**: an access key proves who is calling, and an agent never has more access than its staff member.

**Independent Test**: use keys while access is taken away.

- [X] T010 [US2] Add `AccessKey` and `Database::caller_of` in `framework/kernel/src/access/key.rs`
- [X] T011 [US2] Test bad keys, agents, and 1,000 requests while access is removed in `framework/kernel/tests/access.rs`
- [X] T012 [P] [US2] Search the database and the log for keys in `framework/kernel/tests/access_log.rs`

## Phase 4: User Story 3 - Manage access safely (P2)

**Goal**: nobody gains access, and an active owner is always left.

**Independent Test**: try to gain access, and to lock everyone out.

- [X] T013 [US3] Add the commands in `framework/kernel/src/access/manage.rs`
- [X] T014 [US3] Add `add-owner` in `framework/cli/src/`, and test it in `tests/start/tests/start.rs`
- [X] T015 [US3] Test every way to gain access, and 1,000 rounds of two owners, in `framework/kernel/tests/access.rs`

## Phase 5: Finish

- [X] T016 [P] Write `docs/guides/control-access.md`, and update the other guides and `README.md`
- [X] T017 [P] Update `specs/003-commands/` and `specs/005-safe-retries/` with the new call and errors
- [X] T018 Run every step of `specs/006-identity-permissions/quickstart.md`, and measure the time of the check
- [X] T019 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T020 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then story 1. Story 2 needs the check from story 1. The tests of stories 1 and 2 use the commands of T013,
so that they prepare their data in the same way as a shop.
