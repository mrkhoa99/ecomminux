# Tasks: Tax calculation

**Input**: Design documents from `specs/042-tax-calculation/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 to 3 - Rates, classes and shipping (P1, P2)

- [x] T001 [US1] Write the tests in `modules/tax/tests/settings.rs`, `modules/tax/tests/taxes.rs` and `framework/kernel/tests/money.rs`, and see them fail (FR-001 to FR-008, FR-010)
- [x] T002 [US1] `Amount::percentage_inside` in `framework/kernel/src/money/amount.rs` (FR-006)
- [x] T003 [US1] The tables in `modules/tax/migrations/0001_tax.sql`, and the commands and lists in `modules/tax/src/commands.rs`, `modules/tax/src/queries.rs` and `modules/tax/src/store.rs` (FR-001 to FR-004, FR-010)
- [x] T004 [US1] The calculation in `modules/tax/src/calculate.rs` (FR-005, FR-006)
- [x] T005 [US1] The question and the sums in `modules/tax/src/taxes.rs` (FR-007, FR-008)

## Phase 2: Another calculation (P2)

- [x] T006 Write the tests in `modules/tax/tests/replaced.rs`, and see them fail (FR-009)
- [x] T007 The checks and the time limit in `modules/tax/src/taxes.rs` (FR-009)

## Phase 3: Polish

- [x] T008 Random orders in `modules/tax/tests/random.rs` (SC-001), and 10 callers in `modules/tax/tests/race.rs` (SC-003)
- [x] T009 Measure SC-002 in `modules/tax/tests/speed.rs`, and write the results in `specs/042-tax-calculation/research.md`
- [x] T010 Write `docs/guides/charge-tax.md`, and update `docs/guides/project-structure.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
