# Tasks: Cart totals

**Input**: Design documents from `specs/043-cart-totals/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 to 3 - Sums, codes and what is missing (P1, P2)

- [x] T001 [US1] Write the tests in `modules/checkout/tests/totals.rs` and `modules/checkout/tests/choices.rs`, and see them fail (FR-001 to FR-010)
- [x] T002 [US1] Let other modules read a cart in `modules/cart/src/look.rs`, and offer the checks of codes, postcodes and methods in `modules/promotion/src/api.rs` and `modules/shipping/src/api.rs`
- [x] T003 [US1] The table in `modules/checkout/migrations/0001_checkout.sql`, and the choices in `modules/checkout/src/commands.rs` and `modules/checkout/src/store.rs` (FR-001, FR-002, FR-009, FR-010)
- [x] T004 [US1] The sums and what is missing in `modules/checkout/src/totals.rs` (FR-003 to FR-008)

## Phase 2: Polish

- [x] T005 Random carts in `modules/checkout/tests/random.rs` (SC-001), and changes at the same moment in `modules/checkout/tests/race.rs`
- [x] T006 Measure SC-002 in `modules/checkout/tests/speed.rs`, and write the results in `specs/043-cart-totals/research.md`
- [x] T007 Write `docs/guides/show-totals.md`, and update `docs/guides/build-a-cart.md`, `docs/guides/project-structure.md` and the guides of shipping and tax
- [x] T008 Break the code on purpose, and add tests for what is not noticed
- [x] T009 Compare everything with the spec, and update `specs/README.md`
