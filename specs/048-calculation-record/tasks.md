# Tasks: Calculation record

**Input**: Design documents from `specs/048-calculation-record/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] Write the tests in `modules/sales/tests/calculation.rs`, (FR-001 to FR-009). They were written after the code, so T007 shows that they can fail
- [x] T002 [US1] The facts of `promotion`, `shipping` and `tax` in their `src/record.rs`, and all together in `modules/checkout/src/record.rs` (FR-002 to FR-005, FR-008)
- [x] T003 [US1] [US2] Save and show them in `modules/sales/src/calculation.rs` (FR-001, FR-006, FR-007, FR-009)
- [x] T004 [US3] Examples in `modules/checkout/tests/samples/` (FR-008)
- [x] T005 Random orders in `modules/sales/tests/random.rs` (SC-001), and the speed (SC-002)
- [x] T006 Write `docs/guides/explain-an-order.md`
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
