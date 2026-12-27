# Tasks: Response cache

**Input**: Design documents from `specs/030-response-cache/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Story 1 - Popular pages are there at once (P1)

- [x] T001 [US1] Write the tests for the rules of stories 1 and 2 in `modules/search/tests/cache.rs`, and see them fail (FR-001 to FR-005)
- [x] T002 [US1] Shared endpoints in `framework/kernel/src/api/shared.rs`, with tests in `framework/http/tests/shared.rs` (FR-002, FR-006)
- [x] T003 [US1] The longest life of an answer in `framework/kernel/src/cache/store.rs` (FR-007)
- [x] T004 [US1] Make the list and the filters shared, with their tags, in `modules/search/src/` (FR-001)

## Phase 2: User Story 2 - An edit clears the right pages, and only those (P1)

- [x] T005 [US2] Clear what is different in `modules/search/src/tags.rs` and `modules/search/src/index.rs` (FR-003, FR-004)
- [x] T006 [US2] Clear everything when a rebuild is complete, and nothing before, in `framework/kernel/src/index/` (FR-005)
- [x] T007 [US2] The tags of the catalog in `modules/catalog/src/tags.rs`, cleared by its commands (FR-003)
- [x] T008 [US2] Compare kept pages with new ones after random edits in `modules/search/tests/random_cache.rs` (SC-001)

## Phase 3: User Story 3 - Browsers do not load the same page twice (P2)

- [x] T009 [US3] The mark and "not modified" in `framework/http/src/request.rs` (FR-008)

## Phase 4: Polish

- [x] T010 Measure SC-002 and SC-004, and write the results in `specs/030-response-cache/research.md`
- [x] T011 Update `docs/guides/keep-answers.md`, `docs/guides/find-products.md` and `docs/guides/add-an-endpoint.md`
- [x] T012 Break the code on purpose, and add tests for what is not noticed
- [x] T013 Compare everything with the spec, and update `specs/README.md`
