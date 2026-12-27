# Tasks: Stock reservation

**Input**: Design documents from `specs/038-stock-reservation/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: The tables

- [x] T001 New tables and columns in `modules/inventory/migrations/0002_reservation.sql`

## Phase 2: User Stories 1 to 3

- [x] T002 [US1] [US2] [US3] Write the tests in `modules/inventory/tests/reservations.rs`, and see them fail (FR-001 to FR-010)
- [x] T003 [US3] The locations of a market in `modules/inventory/src/markets.rs`
- [x] T004 [US3] Which location sends what in `modules/inventory/src/allocate.rs`
- [x] T005 [US1] [US2] Reserving, releasing and shipping in `modules/inventory/src/reservations.rs`
- [x] T006 [US1] Reserved pieces in `modules/inventory/src/queries.rs`

## Phase 3: Polish

- [x] T007 [US3] Random orders against a simple calculation in `modules/inventory/src/allocate.rs` (SC-003)
- [x] T008 [US1] [US2] Many callers at once in `modules/inventory/tests/reservation_race.rs` (SC-001), and cut connections in `crash.rs`
- [x] T009 Measure SC-002 in `modules/inventory/tests/speed.rs`, and write the results in `research.md`
- [x] T010 Write `docs/guides/reserve-stock.md`, and update `docs/guides/count-stock.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
