# Implementation Plan: Cart totals

**Branch**: `043-cart-totals` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `checkout` with the choices of a buyer, and one read that asks the cart, the promotions, shipping and tax in this order, and adds
everything up.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, one table in the schema `checkout`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, and small additions to the `api.rs` of `cart`, `promotion` and `shipping`

**Performance Goals**: 100 ms for 100 lines

**Constraints**: everything adds up to the cent. No sum is shown before it is known

**Scale/Scope**: 100 lines, 10 codes, 1,000,000 buyers

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of the others |
| III. Local work is one transaction | Pass | Each choice is one command. Companies are asked only while reading |
| IV. Exact money | Pass | Nothing is rounded here. The parts come from promotions and tax |
| V. One path | Pass | Commands for guests, apps and agents |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Random carts against a simple calculation |
| VII. Named extension points | Pass | Uses the services of shipping and tax. No new ones |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/043-cart-totals/               # spec, plan, research, data-model, quickstart, contracts, tasks
modules/checkout/migrations/0001_checkout.sql
modules/checkout/src/api.rs          # what other modules can use
modules/checkout/src/commands.rs     # the choices
modules/checkout/src/totals.rs       # what everything costs
modules/checkout/src/store.rs
modules/checkout/tests/              # totals, choices, random, race, speed
modules/cart/src/look.rs             # reading a cart, now also for other modules
docs/guides/show-totals.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3 | Over HTTP, with each scenario |
| FR-001, FR-002, FR-009, FR-010, SC-003 | Two guests and an app, each error of the contract, the change log, old choices |
| FR-008 | Nothing for staff in the answer |
| SC-001 | Random carts against a slow and simple calculation |
| SC-002 | Measured |
| Edge cases | Changes at the same moment, and a company that does not answer |

## Complexity Tracking

No exceptions.
