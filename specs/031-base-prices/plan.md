# Implementation Plan: Base prices

**Branch**: `031-base-prices` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module, `pricing`, with one table. One command sets the prices of many variants in one market, and one loads a line of a file. The catalog tells it
which markets and variants there are.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, one new table in the new schema `pricing`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, `modules/pricing`

**Performance Goals**: 100,000 prices in 5 minutes, unchanged ones in 1. Missing prices in 2 seconds

**Constraints**: exact money, no accepted change lost

**Scale/Scope**: 100,000 variants, up to 250 markets

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements. The catalog gets four reads in its `api.rs`. See below |
| II. Modules own their data | Pass | `pricing` never touches the tables of the catalog. It asks `catalog::api` |
| III. Local work is one transaction | Pass | A request or a line is one transaction, with its change log entries |
| IV. Exact money | Pass | `UnitPrice` in millionths, always with its currency. A price in another currency is refused |
| V. One path | Pass | The same commands and permissions for staff, programs and agents |
| VI. Tests prove the hard cases | Pass | The rules are tested before the code. Many callers at the same time |
| VII. Named extension points | Pass | None yet. P3 brings the replaceable calculation |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/031-base-prices/       # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/pricing/
├── migrations/0001_base_price.sql
├── src/lib.rs               # the module
├── src/api.rs               # what other modules can use
├── src/commands.rs          # SetBasePrices
├── src/load.rs              # LoadBasePrices, one line of a file
├── src/queries.rs           # prices of a product, and missing prices
├── src/check.rs             # the rules for a price
├── src/store.rs             # the only place with SQL
└── tests/                   # prices, load, race, http, speed
modules/catalog/src/variant.rs       # variants for other modules. Markets are in market/
framework/kernel/src/api/load.rs     # a line can name its key in another field, here `sku`
shop/                        # the module in the default project
docs/guides/set-prices.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, FR-001 to FR-005 | Set, change, remove and read. Each mistake |
| Story 2 | Each reason why a variant is not in the list, and paging |
| Story 3 | A file with changes, repeats and mistakes |
| FR-008 | Requests over HTTP with each permission |
| SC-004 | 10 callers on the same prices, and loads at the same time |
| SC-001 to SC-003 | Measured |

## Complexity Tracking

| Exception | Why | Simpler way that was not enough |
|---|---|---|
| New reads in `catalog::api` | Prices need the currency of a market, the variant of a SKU, and what a market offers. Only the catalog knows that | Reading its tables would break principle II |
