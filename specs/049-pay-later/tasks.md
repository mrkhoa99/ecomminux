# Tasks: Pay later

**Input**: Design documents from `specs/049-pay-later/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] Write the tests in `modules/payment/tests/later.rs` and `modules/sales/tests/pay_later.rs`, and see them fail. Those of `payment` came together with the code (FR-001 to FR-010, SC-001)
- [x] T002 [US1] [US2] The providers, the command of staff and the end of the time in `modules/payment/src/` (FR-001, FR-005 to FR-007)
- [x] T003 [US1] [US2] Orders in `modules/sales/src/` (FR-002 to FR-004, FR-008, FR-010)
- [x] T004 [US3] The list in `modules/sales/src/unpaid.rs` (FR-009)
- [x] T005 The speed (SC-002)
- [x] T006 Write `docs/guides/pay-later.md`, and update the guides for payments, providers, orders and stuck orders
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
