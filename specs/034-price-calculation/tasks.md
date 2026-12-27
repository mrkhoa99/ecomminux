# Tasks: Price calculation

**Input**: Design documents from `specs/034-price-calculation/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 and 2 - The calculation and its rules (P1)

- [x] T001 [US1] [US2] Write the tests in `modules/pricing/tests/calculate.rs`, and see them fail (FR-001 to FR-007)
- [x] T002 [US1] [US2] The pure calculation and the place in `modules/pricing/src/calculate.rs`, with unit tests
- [x] T003 [US1] Use it in `modules/pricing/src/current.rs` and `src/queries.rs`
- [x] T004 [US2] Use the rules in `modules/pricing/src/periods.rs` and `modules/search/src/index.rs`, with a test in `modules/search/tests/price.rs` (FR-006)

## Phase 2: User Story 3 - The price on a product page (P2)

- [x] T005 [US3] Write the tests in `modules/pricing/tests/shoppers.rs`, and see them fail (FR-008, FR-009)
- [x] T006 [US3] `variants_of_channel` in `modules/catalog/src/variant.rs`, and the endpoint in `modules/pricing/src/queries.rs`

## Phase 3: Polish

- [x] T007 Compare random lines with a simple program in `modules/pricing/tests/random_lists.rs` (SC-001, SC-003)
- [x] T008 Measure SC-002 in `modules/pricing/tests/speed.rs`, and write the result in `research.md`
- [x] T009 Write `docs/guides/change-prices.md`, and update `set-prices.md` and `find-products.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
