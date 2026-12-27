# Tasks: Place an order

**Input**: Design documents from `specs/045-place-order/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Tests for endpoints that prepare something, and see them fail (FR-004, FR-005)
- [x] T002 `Database::prepare_once` in `framework/kernel/src/command/once.rs`, and `Endpoint::prepared` in `framework/kernel/src/api/mod.rs`

## Phase 2: User Stories 1 to 3 (P1, P2)

- [x] T003 Write the tests in `modules/order/tests/orders.rs`, `modules/order/tests/refused.rs` and `modules/order/tests/reads.rs`, and see them fail (FR-001 to FR-010)
- [x] T004 The IDs of the coupons in `modules/checkout/src/totals.rs` (FR-001)
- [x] T005 The tables, the number and the command in `modules/order/src/` (FR-001 to FR-007, FR-009, FR-010)
- [x] T006 The reads in `modules/order/src/queries.rs` (FR-008)

## Phase 3: Polish

- [x] T007 200 buyers in `modules/order/tests/race.rs` (SC-001), and random orders in `modules/order/tests/random.rs` (SC-002)
- [x] T008 Measure SC-003 in `modules/order/tests/speed.rs`, and write the results in `specs/045-place-order/research.md`
- [x] T009 Write `docs/guides/place-an-order.md`, and update `docs/guides/project-structure.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
