# Implementation Plan: Market-specific values

**Branch**: `015-market-values` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

**Status**: approved

## Summary

The module `catalog` gets a table for languages and one for special values. One row holds all special values of a product
in one place and language, and has its own version. Nothing is copied: which value counts is decided when it is read, so
a change of a normal value is visible everywhere at once.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, two new tables in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products, 50 channels and 5 languages, 50 ms for one product, 200 ms for a page of a channel

**Constraints**: no special value breaks a rule, and no accepted change is lost, whatever callers do at the same moment

**Scale/Scope**: 50 languages. A test shop with 1,000,000 rows of special values

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Both tables belong to the catalog. Other modules use `api.rs` |
| III. Local work is one transaction | Pass | All fields of a request and the change log entry are one transaction |
| IV. Exact money | Pass | No money. Numbers stay exact, as in C2 |
| V. One path | Pass | The same commands for staff, apps and agents, with permissions that exist |
| VI. Tests prove the hard cases | Pass | Values, choices, limits, types and languages are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | One new place, `catalog.before_save_special_values`, because FR-010 needs it |
| VIII. Original code | Pass | Designed from the spec. No Magento scope tables or Medusa code were used |

## Project Structure

### Documentation (this feature)

[research.md](./research.md), [data-model.md](./data-model.md), [contracts/http.md](./contracts/http.md) and
[quickstart.md](./quickstart.md).

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0006_special_value.sql
├── src/
│   ├── language/
│   │   ├── mod.rs       # the languages of the shop
│   │   ├── code.rs      # the codes of all languages
│   │   └── store.rs     # loads, saves and locks
│   ├── special/
│   │   ├── mod.rs       # special values, and which one a reader gets. No database
│   │   └── store.rs     # loads and saves
│   ├── commands/language.rs   # add, edit and remove languages
│   ├── commands/special.rs    # save and take back special values
│   ├── queries/special.rs     # one product for a reader, and all of its special values
│   ├── queries.rs, queries/market.rs      # lists: without a name in a language, and names in a channel
│   ├── attribute/store.rs, product_type/store.rs, commands/mod.rs   # count special values too
│   └── api.rs, endpoints.rs, lib.rs
└── tests/               # language, special, and more in race, http, extend and speed
docs/guides/use-special-values.md      # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Values for a market and a channel, taken back, and a normal value that changes. All problems together |
| Story 2 | Add a language and translate. Staff and an agent save at the same time. A number with a language is refused |
| Story 3 | Where each value comes from, all special values, and products without a name in a language |
| Edge cases | One test for each |
| SC-002 | All 64 combinations of the six steps for one product, and the same names in the list of a channel |
| FR-005, SC-003 | 10 callers save values of 1,000 products while choices, limits and types change |
| FR-007 | 10 callers save in one place and language, also after its values were taken back |
| FR-001 | A language is removed, or the main one changed, while values are saved in it |
| FR-010 | A module refuses a special value |
| SC-004 | Measured by hand with 100,000 products, and written in `research.md` |

## Complexity Tracking

No violations.
