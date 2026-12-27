# Tasks: Stock levels

**Input**: Design documents from `specs/037-stock-levels/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: The module

- [x] T001 The new module `modules/inventory` with its tables in `migrations/0001_stock.sql`, and in `shop/src/main.rs`

## Phase 2: User Stories 1 and 2

- [x] T002 [US1] [US2] Write the tests in `modules/inventory/tests/levels.rs`, and see them fail (FR-001 to FR-007, FR-009, FR-010)
- [x] T003 [US1] Locations in `modules/inventory/src/locations.rs`
- [x] T004 [US1] Counts and corrections in `modules/inventory/src/levels.rs` and `store.rs`
- [x] T005 [US1] [US2] Reading in `modules/inventory/src/queries.rs`

## Phase 3: User Story 3

- [x] T006 [US3] Write the tests in `modules/inventory/tests/load.rs`, and see them fail (FR-008)
- [x] T007 [US3] Files in `modules/inventory/src/load.rs`

## Phase 4: Polish

- [x] T008 [US1] Many callers at the same time in `modules/inventory/tests/race.rs` (SC-001), and connections that end in the middle in `modules/inventory/tests/crash.rs`
- [x] T009 Measure SC-002 and SC-003 in `modules/inventory/tests/speed.rs`, and write the results in `research.md`
- [x] T010 Write `docs/guides/count-stock.md`, and update `docs/guides/project-structure.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
