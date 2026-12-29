# Tasks: No audit entries of shoppers

**Input**: Design documents from `specs/066-no-shopper-audit/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] Change the tests in `framework/kernel/tests/{audit,session}.rs` and `modules/customer/tests/accounts.rs` (FR-001 to FR-003)
- [x] T002 [US1] Leave out the entry in `framework/kernel/src/command/tx.rs` (FR-001 to FR-004)
- [x] T003 Update the guide, and name this spec in spec 007
- [x] T004 Break the code on purpose, and add tests for what is not noticed
- [x] T005 Compare everything with the spec, and update `specs/README.md`
