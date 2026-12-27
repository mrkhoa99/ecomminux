# Implementation Plan: Prices in the index

**Branch**: `033-prices-in-index` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `search` depends on `pricing` now. Its index gets two tables with the prices of products and variants. Each price has the time in which it
counts, also in the future, so nobody has to write anything when a sale begins. A kept answer can now end at a moment.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, two new tables in the schema `search`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of `modules/search`, with small additions to `pricing`, `catalog` and the framework

**Performance Goals**: 50 ms for a page of a list, 300 ms for its filters

**Constraints**: exact money, only PostgreSQL, one process for each request

**Scale/Scope**: 200,000 products, 4 channels and 2 languages

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements, but small additions elsewhere. See Complexity Tracking |
| II. Modules own their data | Pass | `search` asks `pricing` and `catalog` through `api.rs`, and has its own copy |
| III. Local work is one transaction | Pass | A product is written with its prices |
| IV. Exact money | Pass | Whole millionths. The periods are a pure function |
| V. One path | Pass | Everybody uses the same request |
| VI. Tests prove the hard cases | Pass | The rules are tested before the code. Random requests are compared with a simple program |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/033-prices-in-index/              # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/search/
├── migrations/0003_price.sql
├── src/price.rs                        # the periods of a product, and the prices of a page
├── src/index.rs, tags.rs               # writes prices, and clears pages
├── src/wanted.rs, filter.rs, list.rs, count.rs
└── tests/price.rs, price_time.rs, and more in cache, random, random_lists, random_cache and speed
modules/pricing/src/periods.rs          # price_periods, price_changes
modules/catalog/src/shop/               # the market of a look and of an open channel
framework/kernel/src/cache/, api/shared.rs   # good_for
docs/guides/find-products.md, keep-answers.md, set-prices.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2 | Requests as a visitor, in two markets |
| Story 3, FR-006, FR-008 | A sale that begins and ends within seconds, with kept pages and without a worker |
| Story 3, scenario 3 | Which kept pages an edit clears |
| FR-002 | Random lists. The periods are compared with `current_prices` at many moments |
| SC-001 | Random products and requests, compared with a simple program |
| SC-002 to SC-004 | Measured |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| `price_periods` and `price_changes` in `pricing` | Only this module knows which price counts when | To read its tables from `search`, which principle II forbids |
| The market in two answers of `catalog` | Prices belong to a market, and lists to a channel | To ask for all markets in each request |
| `good_for` in the framework | A kept page must end when a sale begins | A job that clears pages at midnight. If the worker stands still, prices are wrong |
