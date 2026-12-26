# Tasks: Load more than products

**Input**: Design documents from `specs/022-load-places/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Add `product_key.places` of `data-model.md` in `modules/catalog/migrations/0011_product_key_places.sql`, and compare it in `modules/catalog/src/load/store.rs` (FR-008)
- [x] T002 Find categories, markets and channels in `modules/catalog/src/load/places.rs` (FR-001, FR-005, FR-007)

## Phase 2: User Story 1 - Put products into categories (P1)

- [x] T003 [US1] Save categories in `modules/catalog/src/load/places.rs`, called by `modules/catalog/src/commands/load.rs` (FR-001, FR-002, FR-006)
- [x] T004 [US1] Test it in `modules/catalog/tests/load_places.rs`

## Phase 3: User Story 2 - Bring translations and values of markets (P1)

- [x] T005 [US2] Save special values in `modules/catalog/src/load/places.rs` (FR-003, FR-009), and test it in `modules/catalog/tests/load_places.rs`

## Phase 4: User Story 3 - Say where a product is sold (P2)

- [x] T006 [US3] Save settings of markets and channels in `modules/catalog/src/load/places.rs` (FR-004), and test it in `modules/catalog/tests/load_places.rs`

## Phase 5: Polish

- [x] T007 Loads and staff at the same time (SC-002), in `modules/catalog/tests/race.rs`
- [x] T008 Measure SC-001 in `modules/catalog/tests/speed.rs`, and write the results in `specs/022-load-places/research.md`
- [x] T009 Update `docs/guides/load-products.md`, and run its requests
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
