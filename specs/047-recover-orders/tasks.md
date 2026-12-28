# Tasks: Recover stuck orders

**Input**: Design documents from `specs/047-recover-orders/`

**Tests**: Required by the constitution, principle VI.

- [X] T001 [US1] [US2] Write the tests in `modules/sales/tests/recover.rs`, and see them fail (FR-001 to FR-007)
- [X] T002 [US1] The follower and the job in `modules/sales/src/recover.rs` (FR-001 to FR-005)
- [X] T003 [US2] The list and the action in `modules/sales/src/recover.rs` (FR-006, FR-007)
- [X] T004 [US3] Kill real programs in `shop/tests/crash.rs` (SC-001)
- [X] T005 Write `docs/guides/recover-orders.md`, and update `docs/guides/place-an-order.md`
- [X] T006 Break the code on purpose, and add tests for what is not noticed
- [X] T007 Compare everything with the spec, and update `specs/README.md`
