# Implementation Plan: Cart lines

**Branch**: `039-cart-lines` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `cart` with carts and lines. A cart belongs to the caller of the request, so it needs no secret of its own. Changes save only wishes. Reading asks `catalog`, `pricing` and `inventory` what counts now.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, two tables in the new schema `cart`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and one function in `catalog`

**Performance Goals**: 50 ms for reading 100 lines

**Constraints**: no lost change, no look into another cart

**Scale/Scope**: 1,000,000 carts, 100 lines in each at most

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Only `api.rs` of the other modules |
| III. Local work is one transaction | Pass | One command for each change |
| IV. Exact money | Pass | Prices and totals come from `pricing` |
| V. One path | Pass | Guests, apps and agents use the same commands |
| VI. Tests prove the hard cases | Pass | Many callers on one cart |
| VII. Named extension points | Pass | `cart.before_change_line` |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/039-cart-lines/                   # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/catalog/src/shop/ask.rs         # the market of an open channel, inside a transaction
modules/cart/
├── migrations/0001_cart.sql
├── src/commands.rs                     # add, set, remove, empty
├── src/queries.rs                      # reading, with prices and problems
├── src/store.rs, api.rs, lib.rs
└── tests/lines.rs, race.rs, speed.rs
shop/                                   # has the module in its list
docs/guides/build-a-cart.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3, FR-001 to FR-010, SC-003 | Requests of guests and apps |
| SC-001 | 10 callers with random changes of one cart |
| SC-002 | Measured |
