# Implementation Plan: Price calculation

**Branch**: `034-price-calculation` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `pricing` gets one pure calculation, in `src/calculate.rs`. Everybody who needs a price uses it: staff, shoppers, the index and other modules. It offers the place
`pricing.unit_price`, where modules change a price and give a reason.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, no new tables

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of `modules/pricing`, with one function in `catalog` and one line in `search`

**Performance Goals**: 20 ms for 100 prices

**Constraints**: exact money, pure rules

**Scale/Scope**: 100,000 variants, 20 lists

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 9 requirements, but small additions elsewhere. See Complexity Tracking |
| II. Modules own their data | Pass | `search` and `pricing` use `api.rs` of the others |
| III. Local work is one transaction | Pass | Nothing is saved. Rules cannot use a network |
| IV. Exact money | Pass | The calculation is a pure function. Only the total is rounded |
| V. One path | Pass | One calculation for everybody |
| VI. Tests prove the hard cases | Pass | The rules are tested before the code. Random lines are compared with a simple program |
| VII. Named extension points | Pass | One new place, `pricing.unit_price` |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/034-price-calculation/            # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/pricing/
├── src/calculate.rs                    # the place, the reasons and the calculation. No database
├── src/current.rs                      # finds the input of the calculation
├── src/periods.rs                      # the same rules for the index
├── src/queries.rs                      # the answers for staff and shoppers
└── tests/calculate.rs, shoppers.rs, and more in random_lists and speed
modules/catalog/src/variant.rs          # variants_of_channel
modules/search/src/index.rs             # gives the rules to the periods
docs/guides/set-prices.md, change-prices.md, find-products.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Requests of staff, and unit tests of the pure function |
| Story 2 | Sample modules with rules in both orders, for staff, shoppers and lists |
| Story 3, FR-009 | Requests as a visitor |
| SC-001, SC-003 | Random lists, compared with a simple program, with and without rules |
| SC-002 | Measured |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| `variants_of_channel` in `catalog` | Only this module knows what a channel offers | To answer for every variant, which shows hidden ones |
| One line in `search` | Lists must have the prices with the rules | Rules that count only in the cart. A shopper would see two prices |
