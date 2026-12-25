# Tasks: Categories

**Input**: Design documents from `specs/012-categories/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the storage in `modules/catalog/migrations/0003_category.sql`, with the rules of `data-model.md`
- [X] T002 Write the tree in `modules/catalog/src/category/mod.rs`, and the search for free places in `modules/catalog/src/category/place.rs`, with tests in memory

## Phase 2: User Story 1 - Build the tree (P1)

**Goal**: staff build and sort a tree. **Independent Test**: add, rename, sort and move, and read the tree after each step.

- [X] T003 [US1] Add `AddCategory`, `EditCategory` and `MoveCategory` in `modules/catalog/src/commands/category.rs`, and load, save and lock in `modules/catalog/src/category/store.rs`
- [X] T004 [US1] Add the reads of the tree in `modules/catalog/src/queries.rs`, the endpoints and the permission
- [X] T005 [US1] Test it in `modules/catalog/tests/category.rs`

## Phase 3: User Story 2 - Put products in categories (P1)

**Goal**: products have a place in each category. **Independent Test**: add, sort and remove products in two categories.

- [X] T006 [US2] Add `PlaceProducts` in `modules/catalog/src/commands/placement.rs`
- [X] T007 [US2] Add the lists of products, also for a whole branch, and the categories of a product
- [X] T008 [US2] Test it in `modules/catalog/tests/placement.rs`, also when the space between two products is used up

## Phase 4: User Story 3 - Hide or delete (P2)

**Goal**: categories can be prepared and removed. **Independent Test**: hide, show and delete, and read the tree.

- [X] T009 [US3] Add `DeleteCategory`, and show in the tree what shoppers can see
- [X] T010 [US3] Test it in `modules/catalog/tests/category.rs`

## Phase 5: Finish

- [X] T011 Test moves, sorting and deleting at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T012 [P] Write `docs/guides/use-categories.md`, and update `README.md`
- [X] T013 Run every step of `quickstart.md`, measure SC-003 to SC-005 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T014 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T015 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
