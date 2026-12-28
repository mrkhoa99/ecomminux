# Implementation Plan: Cancel an order

**Branch**: `052-cancel-order` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

`sales` cancels the order, frees its goods and codes, and tells `payment` in the same transaction that it does not want the money any more. `payment` remembers
this, and gives back whatever is there now or comes later.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL. Two columns in `payment.payment`, a new kind of `payment.move`, new reasons in `sales.purchase`

**Testing**: `cargo test` with a real PostgreSQL, a worker, and a bank that fails on purpose

**Target Platform**: Linux server. macOS for development

**Project Type**: the modules `sales` and `payment`

**Performance Goals**: 50 ms for an order with 20 lines

**Constraints**: no network call inside a transaction. No guess about a payment

**Scale/Scope**: millions of orders, few of them cancelled

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements, but two modules. See below |
| II. Modules own their data | Pass | `sales` calls `payment::api::cancel`. `payment` knows nothing about orders |
| III. Local work is one transaction | Pass | Order, goods, codes and the start of the refund together. Jobs ask the provider |
| IV. Exact money | Pass | `Amount` everywhere |
| V. One path | Pass | Staff and buyers share one function. All money moves use the job of Y3 |
| VI. Tests prove the hard cases | Pass | Random failures, many at once, races with a capture |
| VII. Named extension points | Pass | `MoveKind::Release` in the contract for providers |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/052-cancel-order/
modules/payment/migrations/0005_cancel.sql
modules/payment/src/cancel.rs          # what is still owed, the release, the list, and the job for late results
modules/payment/src/{moves,settle,later,provider,store,api,lib}.rs
modules/payment/tests/cancel.rs
modules/sales/migrations/0005_cancel.sql
modules/sales/src/cancel.rs            # the commands of staff and buyers
modules/sales/src/{finish,store,api,lib}.rs
modules/sales/tests/{cancel,cancel_random,speed}.rs
docs/guides/cancel-an-order.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Two modules in one spec | Cancelling an order without giving the money back is wrong, and giving it back has no other user | Two specs: the first one could not be shown working |
