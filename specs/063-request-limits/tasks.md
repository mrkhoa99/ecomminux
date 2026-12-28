# Tasks: Request limits

**Input**: Design documents from `specs/063-request-limits/`

**Tests**: Required by the constitution, principle VI.

- [x] T001 [US1] [US2] [US3] Write the tests in `framework/http/tests/limits.rs` and `src/limit.rs` (FR-001 to FR-006)
- [x] T002 [US1] Both limits in `framework/http/src/limit.rs` (FR-001, FR-002, FR-005)
- [x] T003 [US2] The sender behind a proxy (FR-003, FR-004, FR-008)
- [x] T004 [US3] `Endpoint::counts_as`, and the endpoints for passwords (FR-006)
- [x] T005 The settings and the status in `framework/cli`, with a test in `tests/start` (FR-007)
- [x] T006 Write the guide
- [x] T007 Break the code on purpose, and add tests for what is not noticed
- [x] T008 Compare everything with the spec, and update `specs/README.md`
