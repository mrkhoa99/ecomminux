# Tasks: Products and variants

**Input**: Design documents from `specs/010-products/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Move the default project to `shop/`, and update `Cargo.toml`, `.dockerignore` and `compose.yaml`
- [X] T002 Test that no framework crate uses a module in `tests/start/tests/layers.rs`
- [X] T003 Create `modules/catalog` with its tables in `modules/catalog/migrations/0001_product.sql`, with the rules of `data-model.md`
- [X] T004 Write the product and its rules in `modules/catalog/src/product.rs`, and load and save it in `modules/catalog/src/store.rs`
- [X] T005 Add delivery kinds in `modules/catalog/src/delivery.rs`

## Phase 2: User Story 1 - Create a product (P1)

**Goal**: a product with its variants is saved together. **Independent Test**: create two products, read them, and find them in the list.

- [X] T006 [US1] Add `CreateProduct` in `modules/catalog/src/commands/create.rs`
- [X] T007 [US1] Add the reads in `modules/catalog/src/queries.rs`, and all endpoints in `modules/catalog/src/endpoints.rs`
- [X] T008 [US1] Test creating, limits, the list and permissions in `modules/catalog/tests/product.rs` and `modules/catalog/tests/http.rs`

## Phase 3: User Story 2 - Edit a product (P1)

**Goal**: no edit is lost. **Independent Test**: two edits from the same version.

- [X] T009 [US2] Add `EditProduct` in `modules/catalog/src/commands/edit.rs`
- [X] T010 [US2] Add the place for checks and `variants` for other modules in `modules/catalog/src/api.rs`
- [X] T011 [US2] Test edits in `modules/catalog/tests/product.rs`, other modules in `modules/catalog/tests/extend.rs`, and races in `modules/catalog/tests/race.rs`

## Phase 4: User Story 3 - Decide what is for sale (P2)

**Goal**: draft, active, archived. **Independent Test**: take a product and a variant through all states.

- [X] T012 [US3] Add `SetProductState` in `modules/catalog/src/commands/state.rs`, with tests of every step in `modules/catalog/tests/product.rs`

## Phase 5: Finish

- [X] T013 [P] Write `docs/guides/add-a-delivery-kind.md`, and update the other guides and `README.md`
- [X] T014 Run every step of `quickstart.md` and the new guide, measure SC-003 and SC-004, and write the results in `research.md`
- [X] T015 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T016 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order. Each story uses the one before.
