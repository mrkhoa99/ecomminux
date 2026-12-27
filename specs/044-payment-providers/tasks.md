# Tasks: Payment providers

**Input**: Design documents from `specs/044-payment-providers/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: User Stories 1 to 3 (P1, P2)

- [x] T001 `Tx::add_job_after` in `framework/kernel/src/job/mod.rs`, with a test in `framework/worker/tests/jobs.rs` (FR-006)
- [x] T002 Write the tests in `modules/payment/tests/payments.rs`, `modules/payment/tests/failures.rs` and `modules/payment/tests/methods.rs`, and see them fail (FR-001 to FR-010)
- [x] T003 The contract and the list of providers in `modules/payment/src/provider.rs` (FR-001)
- [x] T004 The tables, and the payments in `modules/payment/src/settle.rs` and `modules/payment/src/store.rs` (FR-002 to FR-008)
- [x] T005 The test provider in `modules/payment/src/test_provider.rs`, and the trial (FR-010)
- [x] T006 The methods in `modules/payment/src/methods.rs`, and the reads in `modules/payment/src/queries.rs` (FR-009)

## Phase 2: Polish

- [x] T007 Random failures in `modules/payment/tests/random.rs` (SC-001), and 20 callers in `modules/payment/tests/race.rs` (SC-002)
- [x] T008 Measure SC-003 in `modules/payment/tests/speed.rs`, and write the results in `specs/044-payment-providers/research.md`
- [x] T009 Write `docs/guides/take-payments.md` and `docs/guides/add-a-payment-provider.md`, and update `docs/guides/project-structure.md` and `docs/guides/work-in-the-background.md`
- [x] T010 Break the code on purpose, and add tests for what is not noticed
- [x] T011 Compare everything with the spec, and update `specs/README.md`
