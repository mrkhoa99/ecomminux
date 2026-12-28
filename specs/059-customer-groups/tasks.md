# Tasks: Customer groups

**Input**: Design documents from `specs/059-customer-groups/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] Write the tests in `modules/customer/tests/groups.rs` (FR-001 to FR-010)
- [x] T002 [US1] The table and the first groups in `migrations/0002_customer_group.sql` (FR-002, FR-004)
- [x] T003 [US1] Add, rename and delete in `src/group.rs` (FR-001, FR-003, FR-007, FR-008)
- [x] T004 [US2] Move customers, and list them, in `src/{group,queries,store}.rs` (FR-005, FR-006, FR-009, FR-010)
- [x] T005 Measure SC-002
- [x] T006 Write `docs/guides/customer-groups.md`
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
