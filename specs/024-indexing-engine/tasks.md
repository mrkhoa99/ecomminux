# Tasks: Indexing engine

**Input**: Design documents from `specs/024-indexing-engine/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Add the table of `data-model.md` in `framework/kernel/migrations/kernel/0009_index_state.sql`
- [x] T002 Add the trait and `Module::indexes` in `framework/kernel/src/index/mod.rs` and `framework/kernel/src/module.rs`, and check them in `framework/kernel/src/registry.rs` (FR-001)

## Phase 2: User Story 1 - Keep an index up to date (P1)

- [x] T003 [US1] Add the steps in `framework/kernel/src/index/steps.rs` (FR-003, FR-008)
- [x] T004 [US1] Run them in `framework/worker/src/indexes.rs` (FR-002), and test them in `framework/worker/tests/indexes.rs`

## Phase 3: User Story 2 - Build it again while it is read (P1)

- [x] T005 [US2] Fill the other place, and change to it, in `framework/kernel/src/index/steps.rs` (FR-004, FR-005, FR-006, FR-009)
- [x] T006 [US2] Read during rebuilds, and use two versions, in `framework/worker/tests/indexes.rs` (SC-001)

## Phase 4: User Story 3 - Survive a crash, and see how far it is (P2)

- [x] T007 [US3] Kill workers in `framework/worker/tests/indexes.rs` (FR-007, SC-002)
- [x] T008 [US3] Show the state in `framework/kernel/src/index/look.rs`, `framework/cli/src/ops.rs` and `framework/cli/src/indexes.rs` (FR-010)

## Phase 5: Polish

- [x] T009 Measure SC-003 in `framework/worker/tests/indexes.rs`, and write the results in `specs/024-indexing-engine/research.md`
- [x] T010 Write `docs/guides/keep-an-index.md` and build its example. Update `docs/guides/project-structure.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
