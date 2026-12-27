# Tasks: Base prices

**Input**: Design documents from `specs/031-base-prices/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Setup

- [x] T001 The module `modules/pricing` with its table, and in `shop/`
- [x] T002 Markets and variants for other modules in `modules/catalog/src/api.rs`, with tests in `modules/catalog/tests/market.rs`

## Phase 2: User Story 1 - Set prices (P1)

- [x] T003 [US1] Write the tests for the rules in `modules/pricing/tests/prices.rs`, and see them fail (FR-001 to FR-005, FR-009)
- [x] T004 [US1] `SetBasePrices` in `modules/pricing/src/commands.rs` and `store.rs`, with the fields of `BasePrice` as in `data-model.md`
- [x] T005 [US1] The prices of a product in `modules/pricing/src/queries.rs`, and `base_prices` in `api.rs` (FR-005, FR-010)
- [x] T006 [US1] Many callers at the same time in `modules/pricing/tests/race.rs` (SC-004)

## Phase 3: User Story 3 - Load a file of prices (P1)

- [x] T007 [US3] Write the tests in `modules/pricing/tests/load.rs`, and see them fail (FR-007)
- [x] T008 [US3] `LoadBasePrices` in `modules/pricing/src/load.rs`

## Phase 4: User Story 2 - Find missing prices (P2)

- [x] T009 [US2] Write the tests in `modules/pricing/tests/prices.rs`, and see them fail (FR-006)
- [x] T010 [US2] The list in `modules/pricing/src/queries.rs`

## Phase 5: Polish

- [x] T011 Permissions and answers over HTTP in `modules/pricing/tests/http.rs` (FR-008)
- [x] T012 Measure SC-001 to SC-003 in `modules/pricing/tests/speed.rs`, and write the results in `specs/031-base-prices/research.md`
- [x] T013 Write `docs/guides/set-prices.md`, and update the other guides and `README.md`
- [x] T014 Break the code on purpose, and add tests for what is not noticed
- [x] T015 Compare everything with the spec, and update `specs/README.md`
