# Tasks: Search and filters

**Input**: Design documents from `specs/027-search-filters/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Write the tests for the clear rules in `modules/search/tests/list.rs`, and see them fail: closed channels, private attributes, hidden categories, drafts, and filters for one variant (FR-002, FR-006)
- [x] T002 Add `index_slot_since` in `framework/kernel/src/index/mod.rs`, with a test in `framework/worker/tests/indexes.rs`
- [x] T003 Add `open_channel`, `public_attributes` and `main_images` in `modules/catalog/src/shop/ask.rs` and `modules/catalog/src/api.rs`
- [x] T004 Version 2 of the index in `modules/search/migrations/0002_search.sql` and `modules/search/src/index.rs`, see `data-model.md`

## Phase 2: User Story 1 - Find products (P1)

- [x] T005 [US1] The endpoint in `modules/search/src/list.rs`, with channel, language, category and words (FR-001, FR-003 to FR-005)

## Phase 3: User Story 2 - Filter (P1)

- [x] T006 [US2] Read filters in `modules/search/src/filter.rs`, and use them in `modules/search/src/list.rs` (FR-006, FR-009)
- [x] T007 [US2] Compare random requests with a simple program in `modules/search/tests/random_lists.rs` (SC-003)

## Phase 4: User Story 3 - Sort and page (P2)

- [x] T008 [US3] The orders and pages in `modules/search/src/list.rs` (FR-007, FR-008)

## Phase 5: Polish

- [x] T009 Measure SC-001 and SC-002 in `modules/search/tests/speed.rs`, and write the results in `specs/027-search-filters/research.md`
- [x] T010 Update `docs/guides/find-products.md`, `docs/guides/keep-an-index.md` and `README.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
