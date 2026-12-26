# Tasks: Full product rebuild

**Input**: Design documents from `specs/026-full-product-rebuild/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Story 1 - Edits do not wait (P1)

- [x] T001 [US1] Add the list in `framework/kernel/migrations/kernel/0010_index_record.sql`, and use it in `framework/kernel/src/index/steps.rs` (FR-001 to FR-003, FR-006)
- [x] T002 [US1] Test it in `framework/worker/tests/indexes.rs`, also with killed workers

## Phase 2: User Story 2 - Shoppers notice nothing (P1)

- [x] T003 [US2] Collect statistics before the change to a new copy, in `framework/kernel/src/index/steps.rs` and `framework/kernel/src/index/mod.rs`, and name the tables in `modules/search/src/index.rs` (FR-004)

- [x] T009 [US2] Do not wait for tables that are in use, in `framework/kernel/src/index/steps.rs`, with a test that fails first (FR-007)

## Phase 3: User Story 3 - See how much is left (P2)

- [x] T004 [US3] Show how many records wait, in `framework/kernel/src/index/look.rs` and `framework/cli/src/indexes.rs` (FR-005)

## Phase 4: Polish

- [x] T005 Measure SC-001 to SC-003 in `modules/search/tests/speed.rs`, and write the results in `specs/026-full-product-rebuild/research.md`
- [x] T006 Update `docs/guides/keep-an-index.md` and `docs/guides/find-products.md`
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
