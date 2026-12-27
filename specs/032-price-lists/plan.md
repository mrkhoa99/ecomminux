# Implementation Plan: Price lists

**Branch**: `032-price-lists` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `pricing` gets price lists. Every price knows since when it counts. When a price or a period changes, what counted until now is copied to a table of past prices. One query reads the
prices that count, and one the lowest price of the 30 days before.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, three new tables and one new column in the schema `pricing`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of `modules/pricing`

**Performance Goals**: 20 ms for the prices of 100 variants, 10 seconds for the period of a list with 100,000 prices

**Constraints**: exact money, the past never changes

**Scale/Scope**: 100,000 variants, 20 lists at the same time

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module. Customer groups are now P5 |
| II. Modules own their data | Pass | Only tables of `pricing` |
| III. Local work is one transaction | Pass | A price and its past are saved together |
| IV. Exact money | Pass | `UnitPrice`. The choice of the lowest price is a pure function |
| V. One path | Pass | The same commands for staff, programs and agents |
| VI. Tests prove the hard cases | Pass | The rules are tested before the code. Random changes are compared with a simple model |
| VII. Named extension points | Pass | None yet |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/032-price-lists/                  # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/pricing/
├── migrations/0002_price_list.sql
├── src/lists.rs                        # AddPriceList, EditPriceList, SetListPrices
├── src/current.rs                      # which price counts, and the former price. Pure
├── src/store/{mod,lists,current}.rs    # the only places with SQL
├── src/api.rs, lib.rs, queries.rs
└── tests/lists.rs, former.rs, random_lists.rs, and more in race and speed
docs/guides/set-prices.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2 | Quantities, periods and mistakes |
| Story 3 | Each scenario, with a shop whose clock is moved |
| FR-007, SC-001 | Random changes and days, compared with a model that remembers everything |
| SC-004 | 10 callers on the same list |
| SC-002, SC-003 | Measured |
