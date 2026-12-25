# Tasks: Safe Retries

**Input**: Design documents from `specs/005-safe-retries/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 [P] Add the table in `framework/kernel/migrations/kernel/0002_request.sql`, as in `data-model.md`
- [X] T002 [P] Add `KeyReused` and `AlreadyDone` in `framework/kernel/src/command/error.rs`, and update `specs/003-commands/`
- [X] T003 [P] Move the test proxy to `framework/kernel/tests/support/mod.rs`

## Phase 2: User Story 1 - Send a request again after a lost answer (P1)

**Goal**: a repeat has no second effect, and gets the first answer.

**Independent Test**: lost answers, failures and kills at random points.

- [X] T004 [P] [US1] Test repeats, failures, lost connections, unknown results and 1,000 random requests in `framework/kernel/tests/retry.rs`
- [X] T005 [P] [US1] Kill a real program and send the request again in `tests/start/tests/command.rs`
- [X] T006 [US1] Add `RetryKey`, `Answer` and `execute_once` in `framework/kernel/src/command/once.rs`
- [X] T007 [US1] Try again after an unknown result in `framework/kernel/src/command/once.rs`

## Phase 3: User Story 2 - Send the same request twice at once (P1)

**Goal**: copies sent together have one effect and one answer.

**Independent Test**: 1,000 groups of 5 copies.

- [X] T008 [US2] Test groups of copies, waiting and the time limit in `framework/kernel/tests/retry.rs`

## Phase 4: User Story 3 - Notice wrong and old keys (P2)

**Goal**: a wrong key never gives a wrong answer.

**Independent Test**: one key for two requests, and for two callers.

- [X] T009 [P] [US3] Test wrong keys, callers, saved data, old answers and removal in `framework/kernel/tests/retry.rs`
- [X] T010 [US3] Add the fingerprint and `remove_old_requests` in `framework/kernel/src/command/once.rs`

## Phase 5: Finish

- [X] T011 [P] Add the sample test in `examples/hello/src/people.rs`, and update `docs/guides/write-a-command.md` and `docs/guides/design-patterns.md`
- [X] T012 Run every step of `specs/005-safe-retries/quickstart.md`
- [X] T013 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T014 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then story 1. Stories 2 and 3 use `execute_once` from story 1.
