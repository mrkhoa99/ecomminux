# Tasks: Product types

**Input**: Design documents from `specs/014-product-types/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the storage in `modules/catalog/migrations/0005_product_type.sql`, with the rules of `data-model.md`

## Phase 2: User Story 1 - Make a type (P1)

**Goal**: staff define a kind of product. **Independent Test**: good and bad input, and the list.

- [X] T002 [US1] Write the type and its rules in `modules/catalog/src/product_type/`
- [X] T003 [US1] Add `AddProductType` in `modules/catalog/src/commands/product_type.rs`, the reads and the endpoints
- [X] T004 [US1] Test it in `modules/catalog/tests/product_type.rs`

## Phase 3: User Story 2 - Create products of a type (P1)

**Goal**: a product has only the fields of its type. **Independent Test**: products with and without a type.

- [X] T005 [US2] Add the type to products in `modules/catalog/src/product.rs`, `modules/catalog/src/store.rs` and all three commands
- [X] T006 [US2] Test it in `modules/catalog/tests/product_type.rs`, and hooks in `modules/catalog/tests/extend.rs`

## Phase 4: User Story 3 - Change or retire a type (P2)

**Goal**: types change without broken products. **Independent Test**: change a type that has products.

- [X] T007 [US3] Add `EditProductType` with the count of products
- [X] T008 [US3] Test it in `modules/catalog/tests/product_type.rs`

## Phase 5: Finish

- [X] T009 Test products and types at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T010 [P] Write `docs/guides/use-product-types.md`, and update `README.md`
- [X] T011 Run every step of `quickstart.md`, measure SC-003 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T012 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T013 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
