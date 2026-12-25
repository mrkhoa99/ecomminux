# Tasks: Hooks

**Input**: Design documents from `specs/009-hooks/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Move the code that catches a panic from `framework/http/src/request.rs` to `framework/kernel/src/panic.rs`
- [X] T002 Add `Place`, `Hook` and the sorted list in `framework/kernel/src/hook/mod.rs`, and `Module::places` and `Module::hooks` in `framework/kernel/src/module.rs`
- [X] T003 Check places and hooks with the rules of `data-model.md` in `framework/kernel/src/registry.rs`, with unit tests
- [X] T004 Give the registry to `Database::new` in `framework/kernel/src/command/database.rs`, and change every call

## Phase 2: User Story 1 - Add a check (P1)

**Goal**: a module refuses a change of another module. **Independent Test**: a sample check with good and bad input.

- [X] T005 [US1] Add `CheckPlace` and `Checking` with read-only access in `framework/kernel/src/hook/check.rs`, and mark a failed place in `framework/kernel/src/command/tx.rs`
- [X] T006 [US1] Test refusals, mistakes, panics, attempts to write, retries, nested commands and 1,000 commands at once in `framework/kernel/tests/hook.rs`

## Phase 3: User Story 2 - Adjust a value (P1)

**Goal**: adjustments run in a clear order. **Independent Test**: two adjustments in both orders.

- [X] T007 [US2] Add `AdjustPlace` with the rule for its value in `framework/kernel/src/hook/adjust.rs`
- [X] T008 [US2] Test all orders of four modules, and a wrong value in the middle, in `framework/kernel/tests/hook.rs`

## Phase 4: User Story 3 - See what runs (P2)

**Goal**: an operator sees places and hooks. **Independent Test**: compare the list with what runs.

- [X] T009 [US3] Add `ecomminux hooks` and the warning for a place that will end in `framework/cli/src/lib.rs`
- [X] T010 [US3] Test the list, the warning and a wrong hook with the real program in `tests/start/tests/hooks.rs`

## Phase 5: Finish

- [X] T011 Add a place and a small module with a check to `examples/hello/src/`, with a test
- [X] T012 [P] Write `docs/guides/add-a-hook.md`, and update the other guides and `README.md`
- [X] T013 Run every step of `quickstart.md` and of the new guide, measure SC-003, and write the results in `research.md`
- [X] T014 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T015 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then story 1 and story 2 in any order, then story 3.
