# Tasks: Finish an order

**Input**: Design documents from `specs/046-finish-order/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 to 3 (P1)

- [X] T001 Write the tests in `modules/sales/tests/finish.rs`, and see them fail (FR-001 to FR-008, SC-002)
- [X] T002 The columns in `modules/sales/migrations/0002_finish.sql`, and the command in `modules/sales/src/finish.rs` (FR-001 to FR-004, FR-008)
- [X] T003 The request of the buyer in `modules/sales/src/finish.rs` (FR-005), and free orders in `modules/sales/src/place.rs` (FR-007)
- [X] T004 The follower and the job in `modules/sales/src/finish.rs` (FR-006)

## Phase 2: Polish

- [X] T005 Random orders and stops in `modules/sales/tests/finish_random.rs` (SC-001)
- [X] T006 Measure SC-003 in `modules/sales/tests/speed.rs`, and write the results in `specs/046-finish-order/research.md`
- [X] T007 Update `docs/guides/place-an-order.md` and `docs/guides/add-an-endpoint.md`
- [X] T008 Break the code on purpose, and add tests for what is not noticed
- [X] T009 Compare everything with the spec, and update `specs/README.md`
