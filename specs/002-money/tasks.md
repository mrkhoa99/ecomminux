# Tasks: Money

**Input**: Design documents from `specs/002-money/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 Create `framework/kernel/src/money/mod.rs` with `MoneyError`, as in the Errors section of `data-model.md`, and export it from `framework/kernel/src/lib.rs`

## Phase 2: Foundation

- [X] T002 [P] Add the 165 currencies from ISO 4217 in `framework/kernel/src/money/currency.rs`, as in `data-model.md` `Currency`, with tests
- [X] T003 [P] Read and write exact decimal text in `framework/kernel/src/money/decimal.rs`, with tests
- [X] T004 [P] Add the three rounding rules in `framework/kernel/src/money/rounding.rs`, as in `data-model.md` `Rounding`, with tests

## Phase 3: User Story 1 - Calculate exact totals (P1)

**Goal**: adding, subtracting, multiplying and comparing are exact, or refused.

**Independent Test**: calculations with known answers in USD, JPY and KWD.

- [X] T005 [P] [US1] Test exact results, mixed currencies, results that are too large, and decimals in `framework/kernel/tests/money.rs`
- [X] T006 [P] [US1] Test saving and reading in PostgreSQL and JSON for every currency in `framework/kernel/tests/money.rs`
- [X] T007 [US1] Implement `Amount` in `framework/kernel/src/money/amount.rs`, as in `data-model.md` `Amount`

## Phase 4: User Story 2 - Split an amount fairly (P1)

**Goal**: the parts of a split always add up.

**Independent Test**: random splits compared with the original amount.

- [X] T008 [P] [US2] Test the split examples, 1,000,000 random splits and refused splits in `framework/kernel/tests/money.rs`
- [X] T009 [US2] Implement `split_evenly` and `split_by` in `framework/kernel/src/money/amount.rs`

## Phase 5: User Story 3 - Use very small unit prices (P2)

**Goal**: a line total is rounded once, by a named rule.

**Independent Test**: the unit price and percentage tables in `contracts/examples.md`.

- [X] T010 [P] [US3] Test every row of both tables in `framework/kernel/tests/money.rs`
- [X] T011 [P] [US3] Implement `UnitPrice` in `framework/kernel/src/money/unit_price.rs`, as in `data-model.md` `UnitPrice`
- [X] T012 [P] [US3] Implement `Rate` in `framework/kernel/src/money/rate.rs`, as in `data-model.md` `Rate`, and `Amount::percentage`

## Phase 6: Finish

- [X] T013 Run every step of `specs/002-money/quickstart.md`
- [X] T014 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T015 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then foundation, then the stories. Stories 2 and 3 use the `Amount` type of story 1.
