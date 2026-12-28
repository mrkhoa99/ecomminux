# Implementation Plan: Capture and refund

**Branch**: `051-capture-refund` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

Every movement of money is a row with its own key. It is saved under the lock of its payment, so the sum is always right. A job then asks the provider, first
"do you know it", then "do it", like for payments.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, a new table `payment.move` and a column in `payment.payment`

**Testing**: `cargo test` with a real PostgreSQL, a worker, and a bank that fails on purpose

**Target Platform**: Linux server. macOS for development

**Project Type**: the module `payment`

**Performance Goals**: a refund is saved in less than 25 ms

**Constraints**: no network call inside a transaction

**Scale/Scope**: millions of payments, few refunds for each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | Only `payment` changes. Others use `payment::api::refund` |
| III. Local work is one transaction | Pass | The row and its job are saved together. The provider is asked later |
| IV. Exact money | Pass | `Amount` everywhere. The amount of the provider is compared |
| V. One path | Pass | Captures and refunds share one table and one job |
| VI. Tests prove the hard cases | Pass | Random failures, many at once, crashes |
| VII. Named extension points | Pass | `Provider::holds_first`, `can_refund`, `move_money`, `find_move` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/051-capture-refund/
modules/payment/migrations/0004_moves.sql
modules/payment/src/moves.rs                # the commands, the job and the answer for staff
modules/payment/src/{provider,store,settle,test_provider,api,lib}.rs
modules/payment/tests/{moves,moves_random}.rs
docs/guides/{refund-a-payment,add-a-payment-provider,take-payments,pay-later}.md
```

## Complexity Tracking

Nothing.
