# Tasks: Module Setup

**Input**: Design documents from `specs/001-module-setup/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI. Every acceptance scenario gets a test.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 Create the workspace in `Cargo.toml`, with shared versions and lints, and `.gitignore`
- [X] T002 [P] Add PostgreSQL 18 for development in `compose.yaml`, and the program image in `Dockerfile`
- [X] T003 [P] Add format, lint, test and minimum Rust version checks in `.github/workflows/ci.yml`

## Phase 2: Foundation

- [X] T004 Define the `Module` trait in `framework/kernel/src/module.rs`, as in `contracts/module.md`
- [X] T005 [P] Define module states in `framework/kernel/src/status.rs`, as in the States section of `data-model.md`

## Phase 3: User Story 1 - Add a module (P1)

**Goal**: a listed module gets its storage and reports "ready".

**Independent Test**: start a sample module on an empty database and read its state.

- [X] T006 [P] [US1] Test dependency order, whatever the list order, in `framework/kernel/src/registry.rs`
- [X] T007 [P] [US1] Test first start, second start, separate schemas and a removed module in `framework/kernel/tests/setup.rs`
- [X] T008 [US1] Sort modules by dependency in `framework/kernel/src/registry.rs`
- [X] T009 [US1] Apply changes through a private one-connection pool in `framework/kernel/src/setup.rs`

## Phase 4: User Story 2 - Understand a failed start (P2)

**Goal**: every mistake stops the start with a message that names the module.

**Independent Test**: start lists with one deliberate mistake each.

- [X] T010 [P] [US2] Test bad names, same name twice, missing module, cycle and a change without a transaction in `framework/kernel/src/registry.rs`
- [X] T011 [P] [US2] Test edited, unknown and failing changes, and that a failure releases the lock, in `framework/kernel/tests/setup.rs`
- [X] T012 [US2] Check the list before any storage changes in `framework/kernel/src/registry.rs`, with the errors in `data-model.md`
- [X] T013 [US2] Turn sqlx errors into errors that name the module and change in `framework/kernel/src/setup.rs`

## Phase 5: User Story 3 - Choose a role (P3)

**Goal**: one program, three roles, safe with several copies.

**Independent Test**: start the real program in each role and read `/status`.

- [X] T014 [P] [US3] Test 100 rounds of 5 concurrent setups in `framework/kernel/tests/setup.rs`
- [X] T015 [P] [US3] Add a test project in `tests/start/src/main.rs`, and test roles, exit codes, 5 real copies, a killed start, a lost database and hidden passwords in `tests/start/tests/start.rs`
- [X] T016 [US3] Read flags and environment in `framework/cli/src/config.rs`, as in `contracts/operator.md`
- [X] T017 [US3] Serve `/live`, `/ready` and `/status` in `framework/cli/src/ops.rs`
- [X] T018 [US3] Join start, role, shutdown and exit codes in `framework/cli/src/lib.rs` and `framework/cli/src/main.rs`

## Phase 6: Finish

- [X] T019 [P] Add the sample project in `examples/hello/`
- [X] T020 [P] Write the short module guide in `docs/guides/add-a-module.md`
- [X] T021 Run every step of `specs/001-module-setup/quickstart.md`
- [X] T022 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T023 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then foundation, then stories 1, 2 and 3, then finish. Stories 2 and 3 both use the code of
story 1. The smallest useful result is the end of phase 3.
