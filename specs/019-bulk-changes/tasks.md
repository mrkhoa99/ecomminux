# Tasks: Bulk changes

**Input**: Design documents from `specs/019-bulk-changes/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [x] T001 Add the trait `Load` and `Endpoint::load` in `framework/kernel/src/api/load.rs`: groups of lines, their order, results, and trying again (FR-007, FR-008, FR-009)
- [x] T002 Read lines and stream results with bounded memory (FR-001) in `framework/http/src/load.rs`
- [x] T003 [P] Test both without the catalog in `framework/http/tests/load.rs`: long, broken and slow input, and clients that read late or not at all
- [x] T004 Add the storage in `modules/catalog/migrations/0009_product_key.sql`, with the rules of `ProductKey.source`, `ProductKey.key` and `ProductKey.product_id` in `data-model.md`

## Phase 2: User Story 1 - Load a file of products (P1)

**Goal**: products from a file are in the shop. **Independent Test**: a file in an empty shop.

- [x] T005 [US1] Turn a line into the changes of a product (FR-003, FR-004, FR-005) in `modules/catalog/src/load/mod.rs`, and find and save keys (FR-002) in `modules/catalog/src/load/store.rs`
- [x] T006 [US1] Add `LoadProduct` in `modules/catalog/src/commands/load.rs` and its endpoint in `modules/catalog/src/endpoints.rs` (FR-010)
- [x] T007 [US1] Show the keys of a product, and find it by its key, in `modules/catalog/src/queries.rs`
- [x] T008 [US1] Test it in `modules/catalog/tests/load.rs`

## Phase 3: User Story 2 - Load it again (P1)

**Goal**: no duplicates and no needless changes. **Independent Test**: the same file twice, also after an interruption.

- [x] T009 [US2] Pass over unchanged lines (FR-006) in `modules/catalog/src/load/store.rs`
- [x] T010 [US2] Test it in `modules/catalog/tests/load.rs`, 5 loads and 5 editors at the same time (SC-004) in `modules/catalog/tests/race.rs`, and 100 killed loads (SC-003) in `tests/start/tests/load.rs`

## Phase 4: User Story 3 - See what went wrong (P2)

**Goal**: every mistake is named with its line. **Independent Test**: a file with one mistake of each kind.

- [x] T011 [US3] Name fields as they are in the file, in `modules/catalog/src/load/mod.rs`
- [x] T012 [US3] Test it in `modules/catalog/tests/load.rs`, and permissions in `modules/catalog/tests/http.rs`

## Phase 5: Polish

- [x] T013 Write `docs/guides/load-products.md`, and run its commands
- [x] T014 Measure SC-001 and SC-002, and write the results in `specs/019-bulk-changes/research.md`
- [x] T015 Upgrade a shop from the version before
- [x] T016 Break the code on purpose, and add tests for what is not noticed
- [x] T017 Compare everything with the spec, and update `specs/README.md`

## Dependencies

- Phase 1 before all stories. Story 1 before stories 2 and 3, which do not depend on each other.
