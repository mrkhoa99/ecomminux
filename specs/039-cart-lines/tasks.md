# Tasks: Cart lines

**Input**: Design documents from `specs/039-cart-lines/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: The module

- [x] T001 The new module `modules/cart` with its tables in `migrations/0001_cart.sql`, and in `shop/src/main.rs`

## Phase 2: User Stories 1 to 3

- [x] T002 [US1] [US2] [US3] Write the tests in `modules/cart/tests/lines.rs` from the spec (FR-001 to FR-010, SC-003)
- [x] T003 [US1] The market of an open channel in `modules/catalog/src/shop/ask.rs`
- [x] T004 [US1] [US3] Changes in `modules/cart/src/commands.rs` and `store.rs`
- [x] T005 [US2] Reading in `modules/cart/src/queries.rs`

## Phase 3: Polish

- [x] T006 [US1] Many callers on one cart in `modules/cart/tests/race.rs` (SC-001)
- [x] T007 Measure SC-002 in `modules/cart/tests/speed.rs`, and write the results in `research.md`
- [x] T008 Write `docs/guides/build-a-cart.md`, and update `docs/guides/project-structure.md`
- [x] T009 Break the code on purpose, and add tests for what is not noticed
- [x] T010 Compare everything with the spec, and update `specs/README.md`
