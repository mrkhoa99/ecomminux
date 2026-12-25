# Implementation Plan: Product types

**Branch**: `014-product-types` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

**Status**: built before the review, approved with the spec

## Summary

The module `catalog` gets a table for types, and a product gets the ID of its type. A type has a list of attribute codes.
It is protected by the same lock as attributes, so no new way to wait or to make a mistake is added.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, one new table, and one new column on `product`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products of one type, 5 s to take out an attribute, 50 ms for a page

**Constraints**: no product has a value that its type does not have, whatever callers do at the same moment

**Scale/Scope**: 500 types

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | The table belongs to the catalog. Other modules see the type through `catalog::api::Product` |
| III. Local work is one transaction | Pass | The type is saved with the product |
| IV. Exact money | Pass | No money here |
| V. One path | Pass | The same commands for staff, apps and agents |
| VI. Tests prove the hard cases | Pass | Products and types are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | `catalog.before_save_product` gets the type too |
| VIII. Original code | Pass | Designed from the spec. No Magento attribute set code or tables were used |

## Project Structure

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0005_product_type.sql
├── src/
│   ├── product_type/
│   │   ├── mod.rs       # the type in memory, and its rules
│   │   └── store.rs     # loads, saves, and counts products with a value
│   ├── commands/product_type.rs    # make and edit a type
│   ├── commands/        # create, edit and set_state also handle the type
│   ├── product.rs, store.rs, queries.rs, endpoints.rs, api.rs
└── tests/               # product_type, and more in race, http, extend and speed
docs/guides/use-product-types.md    # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Make types, all problems together, permissions, the list |
| Story 2 | Options, delivery, attributes and required attributes, with and without a type |
| Story 3 | Change, archive and restore a type that has products |
| Edge cases | One test for each |
| SC-002 | 10 callers save 1,000 products while attributes come and go. Then every value is checked |
| SC-003 | Measured by hand with 100,000 products, and written in `research.md` |

## Complexity Tracking

No violations.
