# Tasks: Markets and channels

**Input**: Design documents from `specs/013-markets-channels/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the storage in `modules/catalog/migrations/0004_market.sql`, with the rules of `data-model.md`

## Phase 2: User Story 1 - Set up markets and channels (P1)

**Goal**: staff prepare and open a market. **Independent Test**: add, edit and open, and read the lists.

- [X] T002 [US1] Write the markets, channels and country codes in `modules/catalog/src/market/`
- [X] T003 [US1] Add the four commands in `modules/catalog/src/commands/market.rs`, the lists, the endpoints and the permission
- [X] T004 [US1] Test it in `modules/catalog/tests/market.rs`

## Phase 3: User Story 2 - Sell a product here and not there (P1)

**Goal**: settings for a market and exceptions for a channel. **Independent Test**: change both, and read the result.

- [X] T005 [US2] Add `SetOffers` in `modules/catalog/src/commands/offer.rs`
- [X] T006 [US2] Test it in `modules/catalog/tests/offer.rs`

## Phase 4: User Story 3 - See what is for sale where (P2)

**Goal**: staff can check the settings. **Independent Test**: each reason why a product is not for sale.

- [X] T007 [US3] Add both reads in `modules/catalog/src/queries/market.rs`
- [X] T008 [US3] Test them in `modules/catalog/tests/offer.rs`

## Phase 5: Finish

- [X] T009 Test countries and settings at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T010 [P] Write `docs/guides/sell-in-markets.md`, and update `README.md`
- [X] T011 Run every step of `quickstart.md`, measure SC-003 and SC-004 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T012 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T013 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
