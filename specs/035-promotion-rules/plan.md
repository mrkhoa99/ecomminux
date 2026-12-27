# Implementation Plan: Promotion rules

**Branch**: `035-promotion-rules` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `promotion` with one table. The calculation is a pure function in `src/calculate.rs`. It gets the lines with their prices, and the running promotions.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, one table in the new schema `promotion`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, with three functions in `catalog`

**Performance Goals**: 50 ms for a cart with 100 lines and 100 promotions

**Constraints**: exact money, pure rules

**Scale/Scope**: 100 running promotions in a market, with up to 1,000 products each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements, but three functions in `catalog`. See Complexity Tracking |
| II. Modules own their data | Pass | Products, categories and prices come from `api.rs` of their modules |
| III. Local work is one transaction | Pass | A command changes one promotion |
| IV. Exact money | Pass | Whole cents. One rounding for each promotion, and `Amount::split_by` for the parts |
| V. One path | Pass | Staff and the later cart use the same calculation |
| VI. Tests prove the hard cases | Pass | The rules are tested before the code. Random carts are compared with a simple program |
| VII. Named extension points | Pass | None yet. A place needs a module that wants it |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/035-promotion-rules/              # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/promotion/
├── migrations/0001_promotion.sql
├── src/calculate.rs                    # the discounts of a cart. No database
├── src/check.rs, commands.rs           # adding and changing a promotion
├── src/cart.rs                         # finds what the calculation needs
├── src/queries.rs, store.rs, api.rs, lib.rs
└── tests/promotions.rs, discounts.rs, random.rs, race.rs, speed.rs
modules/catalog/src/category/store.rs   # categories_of_products, known_products, known_categories
shop/                                   # has the module in its list
docs/guides/run-promotions.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3 | Requests of staff |
| FR-001 to FR-005, FR-010 | Mistakes, permissions and the change log |
| SC-001 | Random carts and promotions, compared with a program that looks at each piece |
| SC-002 | Measured |
| SC-003 | 10 callers |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| Three functions in `catalog` | Only this module knows its tree of categories | To read its tables, which principle II forbids |
