# Tasks: Promotion rules

**Input**: Design documents from `specs/035-promotion-rules/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: The module

- [x] T001 The new module `modules/promotion` with its table in `migrations/0001_promotion.sql`, and in `shop/src/main.rs`
- [x] T002 The categories of products, and unknown IDs, in `modules/catalog`

## Phase 2: User Stories 1 to 3

- [x] T003 [US1] Write the tests in `modules/promotion/tests/promotions.rs`, and see them fail (FR-001 to FR-005, FR-010)
- [x] T004 [US1] [US2] [US3] Write the tests in `modules/promotion/tests/discounts.rs`, and see them fail (FR-003 to FR-009)
- [x] T005 [US1] Add and change promotions in `modules/promotion/src/commands.rs`, `check.rs` and `store.rs`, and read them in `queries.rs`
- [x] T006 [US1] [US2] [US3] The calculation in `modules/promotion/src/calculate.rs`, and trying a cart in `cart.rs` and `queries.rs`
- [x] T007 [US3] Compare with a simple program in `modules/promotion/tests/random.rs` (SC-001)
- [x] T008 [US1] Many callers at the same time in `modules/promotion/tests/race.rs` (SC-003)

## Phase 3: Polish

- [x] T009 Measure SC-002 in `modules/promotion/tests/speed.rs`, and write the result in `research.md`
- [x] T010 Write `docs/guides/run-promotions.md`, and update `docs/guides/project-structure.md`
- [x] T011 Break the code on purpose, and add tests for what is not noticed
- [x] T012 Compare everything with the spec, and update `specs/README.md`
