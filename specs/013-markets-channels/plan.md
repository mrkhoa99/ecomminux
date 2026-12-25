# Implementation Plan: Markets and channels

**Branch**: `013-markets-channels` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

**Status**: built before the review, approved with the spec

## Summary

The module `catalog` gets a table for markets, one for channels, and one for the settings of products in each of them. A
setting is saved only for an exception. Whether a product is offered is calculated when it is read, so opening a market or
changing its default changes one row.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, four new tables in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products and 50 channels, 200 ms for a page of a channel, 50 ms for the places of a product, 1 s for a change of 1,000 products

**Constraints**: no country in two markets, and no lost setting, whatever callers do at the same moment

**Scale/Scope**: 250 markets, 500 channels

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | All tables belong to the catalog. See "Which module" in `research.md` |
| III. Local work is one transaction | Pass | Up to 1,000 products and their change log entries are one transaction |
| IV. Exact money | Pass | Only the currency is saved, with the type from F2 |
| V. One path | Pass | The same commands for staff, apps and agents, with a new permission for markets |
| VI. Tests prove the hard cases | Pass | Countries and settings are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | None is added, because no spec needs one yet |
| VIII. Original code | Pass | Designed from the spec. No Magento scope tables or Medusa code were used |

## Project Structure

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0004_market.sql
├── src/
│   ├── market/
│   │   ├── mod.rs       # markets and channels in memory
│   │   ├── country.rs   # the codes of all countries
│   │   └── store.rs     # loads, saves and locks
│   ├── commands/market.rs   # add and edit markets and channels
│   ├── commands/offer.rs    # offer products, or not
│   ├── queries/market.rs    # lists, and where a product is for sale
│   └── api.rs, endpoints.rs
└── tests/               # market, offer, and more in race, http and speed
docs/guides/sell-in-markets.md    # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Add, edit and open. All problems together |
| Story 2 | Each combination of channel, market and default. 1,000 products at once |
| Story 3 | Each reason why a product is not for sale |
| Edge cases | One test for each |
| FR-002, SC-002 | 10 callers want the same countries, and change the settings of the same products |
| SC-003, SC-004 | Measured by hand with 100,000 products, and written in `research.md` |

## Complexity Tracking

No violations.
