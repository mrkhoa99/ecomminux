# Tasks: Customer accounts

**Input**: Design documents from `specs/056-customer-accounts/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] [US3] Write the tests in `framework/kernel/tests/session.rs` and `modules/customer/tests/accounts.rs` (FR-001 to FR-009, SC-001 to SC-003)
- [x] T002 Sessions and the caller `customer` in the kernel, and the endpoint without a retry key (FR-003, FR-004, FR-008)
- [x] T003 [US1] Accounts and passwords (FR-001, FR-002)
- [x] T004 [US2] Sign in, sign out, and the block (FR-003, FR-005, FR-006)
- [x] T005 [US3] Codes, the job and the messenger (FR-007 to FR-009)
- [x] T006 No secrets in the log or the database (FR-010, SC-004)
- [x] T007 The speed (SC-005)
- [x] T008 Write `docs/guides/sign-in-customers.md`, and update the other guides
- [x] T009 Break the code on purpose, and add tests for what is not noticed
- [x] T010 Compare everything with the spec, and update `specs/README.md`
