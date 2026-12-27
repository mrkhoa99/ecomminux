# Tasks: Price lists

**Input**: Design documents from `specs/032-price-lists/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Setup

- [x] T001 The tables in `modules/pricing/migrations/0002_price_list.sql`, with the columns of `data-model.md`

## Phase 2: User Stories 1 and 2 - Quantities and periods (P1)

- [x] T002 [US1] [US2] Write the tests for the rules in `modules/pricing/tests/lists.rs`, and see them fail (FR-001 to FR-005, FR-008 to FR-010)
- [x] T003 [US1] The commands in `modules/pricing/src/lists.rs` and `src/store/lists.rs`
- [x] T004 [US1] The price that counts in `modules/pricing/src/current.rs`, `src/store/current.rs` and `src/api.rs`
- [x] T005 [US2] Reading lists and their prices in `modules/pricing/src/queries.rs`
- [x] T006 [US1] Many callers at the same time in `modules/pricing/tests/race.rs` (SC-004)

## Phase 3: User Story 3 - The former price (P2)

- [x] T007 [US3] Write the tests in `modules/pricing/tests/former.rs`, and see them fail (FR-006, FR-007)
- [x] T008 [US3] Past prices for each change in `modules/pricing/src/store/`
- [x] T009 [US3] Compare with a simple model after random changes in `modules/pricing/tests/random_lists.rs` (SC-001)

## Phase 4: Polish

- [x] T010 Measure SC-002 and SC-003 in `modules/pricing/tests/speed.rs`, and write the results in `specs/032-price-lists/research.md`
- [x] T011 Update `docs/guides/set-prices.md`
- [x] T012 Break the code on purpose, and add tests for what is not noticed
- [x] T013 Compare everything with the spec, and update `specs/README.md`
