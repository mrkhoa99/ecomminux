# Implementation Plan: Coupon codes

**Branch**: `036-coupon-codes` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `promotion` gets coupons. The calculation of M1 stays as it is. It only gets the promotions whose code is in the cart. Two commands for orders use codes and give them back. They run inside the transaction of the order.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, two new tables and one new column in the schema `promotion`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of `modules/promotion`

**Performance Goals**: 50 ms for a cart, as in M1

**Constraints**: never one use too many, also with several servers

**Scale/Scope**: 100,000 codes in a market

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements, one module |
| II. Modules own their data | Pass | Only tables of `promotion`. An order is only a number |
| III. Local work is one transaction | Pass | The use of a code is saved together with the order |
| IV. Exact money | Pass | Nothing new |
| V. One path | Pass | Staff and the later cart use the same function |
| VI. Tests prove the hard cases | Pass | 200 orders at once, failures halfway, and random carts |
| VII. Named extension points | Pass | None yet |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/036-coupon-codes/                 # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/promotion/
├── migrations/0002_coupon.sql
├── src/coupons.rs                      # adds, changes, uses and gives back
├── src/store/                          # the SQL, now in mod.rs and coupons.rs
├── src/cart.rs                         # finds the promotions of the codes
└── tests/coupons.rs, coupon_race.rs, and codes in random.rs and speed.rs
docs/guides/run-promotions.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 3, FR-001 to FR-005, FR-008 | Requests of staff |
| Story 2, FR-006, FR-007 | A command for orders in the tests, that can fail after it has used a code |
| SC-001 | 200 orders at once, and random orders at the same time |
| SC-002 | Measured |
| SC-003 | The random carts of M1, now with codes |
