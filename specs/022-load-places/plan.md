# Implementation Plan: Load more than products

**Branch**: `022-load-places` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

`LoadProduct` gets four new fields. It finds the categories, markets and channels first, saves the product as before, and
then runs the commands that staff use: `PlaceProducts`, `SetOffers` and `SetSpecialValues`. They are part of the same
transaction, so all rules, hooks and entries in the change log are the same.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: one new column in `catalog.product_key`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change in the module `catalog`

**Performance Goals**: 20,000 products with places in 5 minutes, and again in 30 seconds

**Constraints**: no new way to wait in a circle with other commands

**Scale/Scope**: 5,000 categories, 100 paths and 100 places for values in a line

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements. Images are now C14 |
| II. Modules own their data | Pass | Only the catalog |
| III. Local work is one transaction | Pass | Nested commands |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same commands as staff use |
| VI. Tests prove the hard cases | Pass | Loads and staff at the same time |
| VII. Named extension points | Pass | `BEFORE_SAVE_SPECIAL_VALUES` also runs for loads |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/022-load-places/    # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/catalog/
├── migrations/0011_product_key_places.sql
├── src/load/places.rs    # finds categories, markets and channels, and runs the commands
├── src/load/store.rs     # the stamp
├── src/commands/load.rs  # the new fields
└── tests/load_places.rs
docs/guides/load-products.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 to 3 | Lines with each field. Loaded again, and after changes of staff |
| FR-006 | Mistakes in every field, together with mistakes of the product |
| FR-008 | Each kind of change by staff between two loads |
| SC-001 | Measured |
| SC-002 | Loads and staff at the same time |

## Complexity Tracking

No violations.
