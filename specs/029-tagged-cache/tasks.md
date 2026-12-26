# Tasks: Tagged cache

**Input**: Design documents from `specs/029-tagged-cache/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Story 1 - Keep an answer until its data changes (P1)

- [x] T001 [US1] Write the tests for the clear rules of stories 1 and 2 in `framework/kernel/tests/cache.rs`, and see them fail (FR-001 to FR-005)
- [x] T002 [US1] The tables `cache_clear` and `cache_removal` in `framework/kernel/migrations/kernel/0011_cache.sql`, see `data-model.md`
- [x] T003 [US1] Keep and clear answers in `framework/kernel/src/cache/store.rs` (FR-001, FR-004, FR-007)
- [x] T004 [US1] `Tx::clear` in `framework/kernel/src/command/tx.rs` (FR-002)

## Phase 2: User Story 2 - Never keep an old answer (P1)

- [x] T005 [US2] Read the clears, and stop when that fails, in `framework/kernel/src/cache/follow.rs` (FR-003, FR-005, FR-009)
- [x] T006 [US2] A test with three copies, constant edits and lost connections in `framework/kernel/tests/cache.rs` (SC-001)

## Phase 3: User Story 3 - Stay healthy under load (P2)

- [x] T007 [US3] Make an answer once for all who wait, in `framework/kernel/src/cache/mod.rs` (FR-006, SC-003)
- [x] T008 [US3] The setting and the status in `framework/cli/src/`, with a test in `tests/start/tests/start.rs` (FR-007, FR-008)

## Phase 4: Polish

- [x] T009 Measure SC-002 in `framework/kernel/tests/cache_speed.rs`, and write the results in `specs/029-tagged-cache/research.md`
- [x] T010 Write `docs/guides/keep-answers.md`, and update `docs/guides/project-structure.md` and `README.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
