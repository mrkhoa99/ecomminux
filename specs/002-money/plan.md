# Implementation Plan: Money

**Branch**: `002-money` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

Add a `money` part to the `kernel` crate with five small types: `Currency`, `Amount`, `UnitPrice`, `Rate`
and `Rounding`. An amount is a whole number of the currency's smallest unit. Every calculation that can go
wrong returns a `Result`. No new dependency is needed.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new. `serde`, `sqlx` and `thiserror` are already in `kernel`

**Storage**: PostgreSQL 18. `bigint` for amounts and unit prices, `text` for the currency code

**Testing**: `cargo test`. Example tables, 1,000,000 random splits, and a save-and-read test on PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: library, used by every module that handles money

**Performance Goals**: 1,000,000 splits in a few seconds in a test build

**Constraints**: no floating point anywhere, including tests and JSON

**Scale/Scope**: 165 currencies. Amounts up to about 92 quadrillion (92,000,000,000,000,000) USD

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | Framework code only. It has no tables and uses no module |
| III. Local work is one transaction | Not used | |
| IV. Exact money | Pass | This spec provides it. All functions are pure |
| V. One path | Pass | One JSON form for people, apps and agents |
| VI. Tests prove the hard cases | Pass | Every scenario has a test. Saving is tested on PostgreSQL |
| VII. Named extension points | Pass | The API is public, see [contracts/money.md](./contracts/money.md) |
| VIII. Original code | Pass | Currency data comes from the ISO 4217 list |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/002-money/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── money.md         # Rust API, JSON and storage
│   └── examples.md      # calculations with the agreed answers
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── src/
│   ├── lib.rs               # exports `money`
│   └── money/
│       ├── mod.rs           # exports, MoneyError
│       ├── currency.rs      # Currency and the ISO 4217 table
│       ├── decimal.rs       # exact reading and writing of decimal text
│       ├── amount.rs        # Amount: add, subtract, compare, split
│       ├── unit_price.rs    # UnitPrice
│       ├── rate.rs          # Rate, for percentages
│       └── rounding.rs      # Rounding, and the only place that rounds
└── tests/money.rs           # examples.md, random splits, PostgreSQL
```

**Structure Decision**: part of `kernel`, not a new crate, because every module needs it and it adds no
dependency.

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3, SC-002 | Every row of [contracts/examples.md](./contracts/examples.md) |
| SC-001 | 1,000,000 random splits with a fixed seed, including the largest amounts |
| SC-003 | Save and read in PostgreSQL and in JSON, for all 165 currencies |
| SC-004 | Every function that takes two amounts, with two currencies |
| Edge cases | Results that are too large, negative amounts, bad weights, unknown currencies |

## Complexity Tracking

No violations.
