# Tasks: Scheduled jobs

**Input**: Design documents from `specs/064-scheduled-jobs/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] Write the tests in `framework/worker/tests/schedules.rs` (FR-001 to FR-007)
- [x] T002 [US1] The table and `src/job/schedule.rs` in the kernel (FR-001 to FR-004)
- [x] T003 [US1] The check at the start in `src/registry.rs` (FR-005)
- [x] T004 [US1] Every worker looks at the schedules (FR-002)
- [x] T005 [US2] The clean-up of the platform in `src/job/clean.rs` (FR-006)
- [x] T006 The next times in `/status` (FR-007)
- [x] T007 Update the guides
- [x] T008 Break the code on purpose, and add tests for what is not noticed
- [x] T009 Compare everything with the spec, and update `specs/README.md`
