# Tasks: Coupon codes

**Input**: Design documents from `specs/036-coupon-codes/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 and 3

- [x] T001 [US1] [US3] Write the tests in `modules/promotion/tests/coupons.rs`, and see them fail (FR-001 to FR-005, FR-008)
- [x] T002 [US1] The tables in `modules/promotion/migrations/0002_coupon.sql`, and `needs_code` in `commands.rs`, `store/mod.rs` and `queries.rs`
- [x] T003 [US1] [US3] Add and change codes in `modules/promotion/src/coupons.rs` and `src/store/coupons.rs`
- [x] T004 [US1] Codes in a cart in `modules/promotion/src/cart.rs`

## Phase 2: User Story 2

- [x] T005 [US2] Write the tests in `modules/promotion/tests/coupon_race.rs`, and see them fail (FR-006, FR-007, SC-001)
- [x] T006 [US2] Use codes and give them back in `modules/promotion/src/coupons.rs`

## Phase 3: Polish

- [x] T007 [US1] Codes in the random carts of `modules/promotion/tests/random.rs` (SC-003)
- [x] T008 Measure SC-002 in `modules/promotion/tests/speed.rs`, and write the result in `research.md`
- [x] T009 Update `docs/guides/run-promotions.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
