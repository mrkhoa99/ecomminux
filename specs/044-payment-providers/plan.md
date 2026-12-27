# Implementation Plan: Payment providers

**Branch**: `044-payment-providers` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `payment` with the methods of each market, the payments, and a list of providers that other modules can extend. A payment is
saved first, then the provider is asked without a transaction, and then the answer is saved. A job finishes what stays open. The kernel gets
one function, for jobs that begin later.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, three tables in the schema `payment`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP and with providers that fail on purpose

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, and one function in the kernel

**Performance Goals**: 25 ms more than the provider needs

**Constraints**: no guess about a result. No network call in a transaction

**Scale/Scope**: up to 20 methods for each market, millions of payments

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of `catalog` |
| III. Local work is one transaction | Pass | The provider is asked between two commands. The job and the key make a crash safe |
| IV. Exact money | Pass | The provider says which amount it approved, and it is compared |
| V. One path | Pass | Commands for people, apps and agents |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. A crash at each point, and random failures |
| VII. Named extension points | Pass | The place `payment.providers` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/044-payment-providers/         # spec, plan, research, data-model, quickstart, contracts, tasks
framework/kernel/src/job/mod.rs      # `Tx::add_job_after`
modules/payment/migrations/0001_payment.sql
modules/payment/src/api.rs           # what other modules can use
modules/payment/src/provider.rs      # the contract for providers, and their list
modules/payment/src/test_provider.rs
modules/payment/src/settle.rs        # start, ask, save the answer, and the job
modules/payment/src/methods.rs       # the methods of a market
modules/payment/src/queries.rs, store.rs
modules/payment/tests/               # payments, failures, methods, random, race, speed
docs/guides/take-payments.md, docs/guides/add-a-payment-provider.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2 | With the test provider and a worker, and with a provider that fails on purpose |
| Story 3 | Over HTTP, with each error of the contract, the permissions and the change log |
| SC-001 | Random failures. The provider counts who has paid |
| SC-002 | 20 callers at once |
| SC-003 | Measured |

## Complexity Tracking

No exceptions.
