# Tasks: Audit as a module

**Input**: Design documents from `specs/068-audit-module/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US3] Tests for a recorder of a project: one, two and none (FR-002, FR-003, FR-008)
- [x] T002 [US3] `Recorder` in the framework, called by `Tx` and `Database` (FR-002, FR-003)
- [x] T003 [US1] Test: a database of the version before keeps its entries and rights (FR-005)
- [x] T004 [US1] The module with its tables, its recorder and the clean-up (FR-001, FR-004, FR-005, FR-010)
- [x] T005 [US1] Move the tests of entries, and the test with many kills (FR-003, FR-004)
- [x] T006 [US2] The names of callers from the framework (FR-009)
- [x] T007 [US2] Search and endpoints in the module, with their tests (FR-006)
- [x] T008 [US2] Commands of modules for operators, and `audit` as the first one (FR-006, FR-007)
- [x] T009 Remove the audit code from the framework, and test that it names no audit table (FR-001)
- [x] T010 Update the guides, and name this spec in the specs 007 and 066
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
