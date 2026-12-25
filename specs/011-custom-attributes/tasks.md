# Tasks: Custom attributes

**Input**: Design documents from `specs/011-custom-attributes/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Fix the answer for one product in `modules/catalog/src/queries.rs`: it had the field `variants` twice. Refuse repeated fields in `modules/catalog/tests/support/mod.rs`
- [X] T002 Add the storage in `modules/catalog/migrations/0002_attribute.sql`, with the rules of `data-model.md`
- [X] T003 Write the attribute and its rules in `modules/catalog/src/attribute/mod.rs`, and the check of a value in `modules/catalog/src/attribute/value.rs`

## Phase 2: User Story 1 - Add an attribute (P1)

**Goal**: staff add a field while the shop runs. **Independent Test**: add one of each kind, and read the list.

- [X] T004 [US1] Add `AddAttribute` in `modules/catalog/src/commands/attribute.rs`, and load and save in `modules/catalog/src/attribute/store.rs`
- [X] T005 [US1] Add the reads in `modules/catalog/src/queries.rs`, the endpoints and the permission
- [X] T006 [US1] Test it in `modules/catalog/tests/attribute.rs` and `modules/catalog/tests/http.rs`

## Phase 3: User Story 2 - Fill in values (P1)

**Goal**: values are checked and saved with the product. **Independent Test**: good and bad values of each kind.

- [X] T007 [US2] Add values to products and variants in `modules/catalog/src/product.rs` and `modules/catalog/src/store.rs`, and to all three commands
- [X] T008 [US2] Test values, limits and required values in `modules/catalog/tests/value.rs`, and hooks in `modules/catalog/tests/extend.rs`

## Phase 4: User Story 3 - Change or retire (P2)

**Goal**: rules change without broken values. **Independent Test**: change each rule while products use it.

- [X] T009 [US3] Add `EditAttribute` with the count of broken values and the lock
- [X] T010 [US3] Test each change in `modules/catalog/tests/attribute.rs`, and saves at the same time in `modules/catalog/tests/race.rs`

## Phase 5: Finish

- [X] T011 [P] Write `docs/guides/use-attributes.md`, and update `README.md`
- [X] T012 Run every step of `quickstart.md`, measure SC-003 and SC-004 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T013 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T014 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
