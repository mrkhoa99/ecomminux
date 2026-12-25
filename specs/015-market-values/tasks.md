# Tasks: Market-specific values

**Input**: Design documents from `specs/015-market-values/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the storage in `modules/catalog/migrations/0006_special_value.sql`, with the rules of `data-model.md`
- [X] T002 Write the special values, and which one a reader gets, in `modules/catalog/src/special/`

## Phase 2: User Story 1 - A different value in one place (P1)

**Goal**: a market or channel has its own texts and values. **Independent Test**: works without any language.

- [X] T003 [US1] Add `SetSpecialValues` in `modules/catalog/src/commands/special.rs`, with the new place for hooks in `modules/catalog/src/api.rs`
- [X] T004 [US1] Count special values when attributes and types change, in `modules/catalog/src/attribute/store.rs` and `modules/catalog/src/product_type/store.rs`
- [X] T005 [US1] Test it in `modules/catalog/tests/special.rs`, and hooks in `modules/catalog/tests/extend.rs`

## Phase 3: User Story 2 - Translate a product (P1)

**Goal**: texts in several languages. **Independent Test**: all six steps.

- [X] T006 [US2] Write languages and their codes in `modules/catalog/src/language/`, and the commands in `modules/catalog/src/commands/language.rs`
- [X] T007 [US2] Test languages in `modules/catalog/tests/language.rs`, and all combinations of the six steps in `modules/catalog/tests/special.rs`

## Phase 4: User Story 3 - See where a value comes from (P2)

**Goal**: staff find mistakes and missing translations. **Independent Test**: read values, and list products without a name.

- [X] T008 [US3] Add the reads in `modules/catalog/src/queries/special.rs`, `modules/catalog/src/queries.rs` and `modules/catalog/src/queries/market.rs`
- [X] T009 [US3] Test them in `modules/catalog/tests/special.rs`

## Phase 5: Finish

- [X] T010 Test values, attributes, types and languages at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T011 [P] Write `docs/guides/use-special-values.md`, and update `README.md`
- [X] T012 Run every step of `quickstart.md`, measure SC-004 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T013 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T014 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
