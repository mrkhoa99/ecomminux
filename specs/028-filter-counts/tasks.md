# Tasks: Filter counts

**Input**: Design documents from `specs/028-filter-counts/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Write the tests for the clear rules in `modules/search/tests/count.rs`, and see them fail: own filters, one variant, private attributes, closed channels (FR-001 to FR-006)
- [x] T002 Move what both requests need from `modules/search/src/list.rs` to `modules/search/src/wanted.rs`
- [x] T003 Add `filter_attributes` and `option_names` in `modules/catalog/src/shop/ask.rs` and `modules/catalog/src/api.rs` (FR-007)

## Phase 2: User Story 1 - See what can be chosen (P1)

- [x] T004 [US1] The endpoint in `modules/search/src/count.rs`, see `data-model.md` (FR-001 to FR-004, FR-006, FR-008)

## Phase 3: User Story 2 - Choose more than one value (P1)

- [x] T005 [US2] Own filters do not count, in `modules/search/src/count.rs` (FR-005)
- [x] T006 [US2] Compare random requests with a simple program in `modules/search/tests/random_lists.rs` (SC-003)

## Phase 4: User Story 3 - Read them in my language (P2)

- [x] T007 [US3] Names in the wanted language, in `modules/search/src/count.rs` (FR-007)

## Phase 5: Polish

- [x] T008 Measure SC-001 and SC-002 in `modules/search/tests/speed.rs`, and write the results in `specs/028-filter-counts/research.md`
- [x] T009 Update `docs/guides/find-products.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
