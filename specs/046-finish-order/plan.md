# Implementation Plan: Finish an order

**Branch**: `046-finish-order` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

One command finishes an order with the result of its payment. An endpoint calls it for the buyer, after asking the provider. A follower of the
change log adds a job for each payment with a result, and the job calls the same command.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, two columns more in `"order".purchase`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP and with a worker

**Target Platform**: Linux server. macOS for development

**Project Type**: a part of the module `order`

**Performance Goals**: 50 ms for an order with 20 lines, without the provider

**Constraints**: no network call in a transaction. No guess about a payment

**Scale/Scope**: millions of orders

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of `payment`, `inventory` and `promotion` |
| III. Local work is one transaction | Pass | State, stock and codes together. The provider is asked before it |
| IV. Exact money | Pass | No calculation |
| V. One path | Pass | The buyer and the job use the same command |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Many callers, random stops |
| VII. Named extension points | Pass | The change log tells others |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/046-finish-order/
modules/order/migrations/0002_finish.sql
modules/order/src/finish.rs           # the command, the request of the buyer, the follower and the job
modules/order/src/{place,store,lib,api}.rs
modules/order/tests/                  # finish, finish_random, speed
docs/guides/place-an-order.md, docs/guides/add-an-endpoint.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3 | Over HTTP, with the test provider, the follower and a worker |
| SC-001 | Random orders, tokens, callers and stops |
| SC-002 | 20 callers for one order |
| SC-003 | Measured |

## Complexity Tracking

No exceptions.
