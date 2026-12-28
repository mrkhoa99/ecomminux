# Tasks: Cancel an order

**Input**: Design documents from `specs/052-cancel-order/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US3] Write the tests in `modules/payment/tests/cancel.rs` (FR-003 to FR-005, FR-008)
- [x] T002 [US1] [US2] Write the tests in `modules/sales/tests/cancel.rs` and `cancel_random.rs` (FR-001 to FR-010, SC-001, SC-002)
- [x] T003 [US1] [US3] The columns, `cancel`, the release and the list in `modules/payment/src/cancel.rs` (FR-003 to FR-005, FR-008)
- [x] T004 [US1] [US2] The commands in `modules/sales/src/cancel.rs` (FR-001, FR-002, FR-006, FR-007, FR-009, FR-010)
- [x] T005 The speed (SC-003)
- [x] T006 Write `docs/guides/cancel-an-order.md`, and update the guides for orders, payments and providers
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
