# Tasks: Product index

**Input**: Design documents from `specs/025-product-index/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Write the more exact entries in `modules/catalog/src/commands/` (`placement.rs`, `category.rs`, `market.rs`, `attribute.rs`)
- [x] T002 Show how products look in shops, in `modules/catalog/src/shop/mod.rs` and `modules/catalog/src/shop/store.rs` (FR-001 to FR-005)

## Phase 2: User Story 1 - An edited product is soon right (P1)

- [x] T003 [US1] Add the module with its tables and index in `modules/search/`, as in `data-model.md`, and list it in `shop/src/main.rs` (FR-009)
- [x] T004 [US1] Edit products and read the index, in `modules/search/tests/index.rs`

## Phase 3: User Story 2 - A change of something else reaches its products (P1)

- [x] T005 [US2] Find the products that a change concerns, in `modules/catalog/src/shop/changes.rs` (FR-006, FR-007)
- [x] T006 [US2] Random changes and a rebuild in `modules/search/tests/random.rs` (SC-002)

## Phase 4: User Story 3 - See what the index has (P2)

- [x] T007 [US3] Add the request in `modules/search/src/queries.rs`, and test it over HTTP in `modules/search/tests/http.rs` (FR-008)

## Phase 5: Polish

- [x] T008 Measure SC-001 and SC-003 in `modules/search/tests/speed.rs`, and write the results in `specs/025-product-index/research.md`
- [x] T009 Write `docs/guides/find-products.md` and follow it. Update `docs/guides/project-structure.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
