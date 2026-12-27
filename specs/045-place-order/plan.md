# Implementation Plan: Place an order

**Branch**: `045-place-order` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `order`. A request first asks for the totals, without a transaction. Then one command saves the order with its reservation, codes
and payment, and empties the cart. The kernel gets a kind of endpoint that prepares something before its command, and that finds the first
answer to a repeat before it prepares anything.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, two tables in the schema `order`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP and with companies that fail on purpose

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, one function in the kernel, and one field in `checkout`

**Performance Goals**: 150 ms for an order with 20 lines, in 99 of 100 cases

**Constraints**: no network call in a transaction. Nobody pays more than they have agreed to

**Scale/Scope**: up to 1,000 lines for each order, millions of orders

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of the others |
| III. Local work is one transaction | Pass | Order, reservation, codes, payment and cart. Companies are asked before it |
| IV. Exact money | Pass | The totals are copied, never calculated again. The table checks that they add up |
| V. One path | Pass | One command for all callers |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. The last piece, a changed cart, a lost answer |
| VII. Named extension points | Pass | None is needed yet. The change log tells others about new orders |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/045-place-order/                # spec, plan, research, data-model, quickstart, contracts, tasks
framework/kernel/src/command/once.rs  # `Database::prepare_once`
framework/kernel/src/api/mod.rs       # `Prepare`, `Endpoint::prepared`
modules/checkout/src/totals.rs        # the IDs of the coupons
modules/order/migrations/0001_order.sql
modules/order/src/api.rs              # what other modules can use
modules/order/src/place.rs            # the request, and the command
modules/order/src/number.rs           # the number for people
modules/order/src/queries.rs, store.rs
modules/order/tests/                  # orders, refused, reads, race, random, speed
docs/guides/place-an-order.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3 | Over HTTP, with each error of the contract, the permissions and the change log |
| FR-005 | In the kernel with a preparation that counts, and over HTTP after a price has changed |
| SC-001 | 200 buyers at once |
| SC-002 | Random orders, while prices, carts and codes change |
| SC-003 | Measured |

## Complexity Tracking

No exceptions.
