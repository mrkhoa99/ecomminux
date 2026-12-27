# Tasks: Replaceable services

**Input**: Design documents from `specs/040-replaceable-services/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 and 2 - Replace a service, but only once (P1)

- [x] T001 [US1] Write the tests in `framework/kernel/tests/service.rs` and in `framework/kernel/src/registry.rs`, and see them fail (FR-001 to FR-006, SC-001)
- [x] T002 [US1] `Service`, `Offer`, `Replacement` and `Services` in `framework/kernel/src/service.rs`, and the lists in `framework/kernel/src/module.rs` (FR-001, FR-002)
- [x] T003 [US2] Check and collect them in `framework/kernel/src/registry.rs` (FR-004, FR-005)
- [x] T004 [US1] `Database::services` and `Tx::services` in `framework/kernel/src/command/` (FR-003)

## Phase 2: User Story 3 - See what is used (P2)

- [x] T005 [US3] Write the tests with the real program in `tests/start/tests/services.rs`, and see them fail (FR-007, FR-008)
- [x] T006 [US3] `ecomminux services` and the lines at the start in `framework/cli/src/services.rs`

## Phase 3: Polish

- [x] T007 A service and a module that replaces it in `examples/hello/src/`, with a test
- [x] T008 Write `docs/guides/replace-a-service.md`, and update `docs/guides/design-patterns.md` and `docs/guides/project-structure.md`
- [x] T009 Measure SC-002, and write the results in `specs/040-replaceable-services/research.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
