# Implementation Plan: Recover stuck orders

**Branch**: `047-recover-orders` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A follower gives each new order a job that looks at it after an hour, and tries again every hour until the order is finished. Staff get a list and an
action. Both use the command that finishes orders.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, no new tables or columns

**Testing**: `cargo test` with a real PostgreSQL, a worker, and real programs that are killed

**Target Platform**: Linux server. macOS for development

**Project Type**: a part of the module `sales`

**Performance Goals**: none. Few orders are stuck

**Constraints**: no network call in a transaction. No guess about a payment

**Scale/Scope**: millions of orders, thousands of stuck ones after a long failure

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 7 requirements, one module |
| II. Modules own their data | Pass | Uses only `payment::api` |
| III. Local work is one transaction | Pass | The provider is asked before the transaction |
| IV. Exact money | Pass | No calculation |
| V. One path | Pass | The buyer, both jobs and staff use the same command |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Real programs are killed |
| VII. Named extension points | Pass | None are needed |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/047-recover-orders/
modules/sales/src/recover.rs          # the follower, the job, the list and the action of staff
modules/sales/src/{store,lib,api}.rs
modules/sales/tests/recover.rs
shop/tests/crash.rs                   # kills the real program
docs/guides/recover-orders.md, docs/guides/place-an-order.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2 | Over HTTP, with a provider that can fail, and a worker |
| Story 3, SC-001 | Copies of the real program, killed while buyers order |

## Complexity Tracking

No exceptions.
