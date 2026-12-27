# Tasks: Shipping rates

**Input**: Design documents from `specs/041-shipping-rates/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 and 2 - Methods, prices and places (P1, P2)

- [x] T001 [US1] Write the tests in `modules/shipping/tests/methods.rs` and `modules/shipping/tests/rates.rs`, and see them fail (FR-001 to FR-007, FR-009)
- [x] T002 [US1] The countries of a market in `modules/catalog/src/market/mod.rs`
- [x] T003 [US1] The tables in `modules/shipping/migrations/0001_shipping.sql`, and the rules for a method in `modules/shipping/src/check.rs` (FR-001 to FR-004)
- [x] T004 [US1] The commands and lists in `modules/shipping/src/commands.rs`, `modules/shipping/src/queries.rs` and `modules/shipping/src/store.rs` (FR-005, FR-009)
- [x] T005 [US1] The calculation in `modules/shipping/src/rates.rs` (FR-002 to FR-007)

## Phase 2: User Story 3 - Ask a shipping company (P1)

- [x] T006 [US3] Write the tests in `modules/shipping/tests/replaced.rs`, and see them fail (FR-008)
- [x] T007 [US3] The service, the checks and the time limit in `modules/shipping/src/rates.rs` (FR-008)

## Phase 3: Polish

- [x] T008 Random requests in `modules/shipping/tests/random.rs` (SC-001), and 10 callers in `modules/shipping/tests/race.rs` (SC-003)
- [x] T009 Measure SC-002 in `modules/shipping/tests/speed.rs`, and write the results in `specs/041-shipping-rates/research.md`
- [x] T010 Write `docs/guides/offer-shipping.md`, and update `docs/guides/project-structure.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
