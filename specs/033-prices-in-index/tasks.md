# Tasks: Prices in the index

**Input**: Design documents from `specs/033-prices-in-index/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: What the index needs

- [x] T001 `good_for` for kept answers in `framework/kernel/src/cache/` and `src/api/shared.rs`, with tests (FR-008)
- [x] T002 The periods of a price in `modules/pricing/src/periods.rs`, compared with `current_prices` in `modules/pricing/tests/random_lists.rs` (FR-002)
- [x] T003 `period_changed` in `modules/pricing/src/lists.rs` (FR-007)
- [x] T004 The market of a look and of an open channel in `modules/catalog/src/shop/`

## Phase 2: User Stories 1 and 2 - Sort and filter (P1)

- [x] T005 [US1] [US2] Write the tests in `modules/search/tests/price.rs`, and see them fail (FR-001 to FR-005, FR-010)
- [x] T006 [US1] The tables in `modules/search/migrations/0003_price.sql`, and writing them in `src/index.rs` and `src/price.rs`
- [x] T007 [US1] Prices and orders in `modules/search/src/list.rs`
- [x] T008 [US2] The filter in `modules/search/src/filter.rs` and `src/wanted.rs`, and its range in `src/count.rs`
- [x] T009 [US2] Compare with a simple program in `modules/search/tests/random_lists.rs` (SC-001)

## Phase 3: User Story 3 - Right at every moment (P1)

- [x] T010 [US3] Write the tests in `modules/search/tests/price_time.rs` and `cache.rs`, and see them fail (FR-006 to FR-009)
- [x] T011 [US3] Tags in `modules/search/src/tags.rs`, and the end of kept pages
- [x] T012 [US3] Random prices in `modules/search/tests/random.rs` and `random_cache.rs`

## Phase 4: Polish

- [x] T013 Measure SC-002 to SC-004 in `modules/search/tests/speed.rs`, and write the results in `research.md`
- [x] T014 Update `docs/guides/find-products.md`, `keep-answers.md` and `set-prices.md`
- [x] T015 Break the code on purpose, and add tests for what is not noticed
- [x] T016 Compare everything with the spec, and update `specs/README.md`
