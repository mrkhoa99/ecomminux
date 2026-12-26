# Implementation Plan: Product index

**Branch**: `025-product-index` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

A new module `search` has three tables and an `Index` of F16. The catalog gets two functions in its `api.rs`: how products
look in shops, and which products a change concerns. A few commands of the catalog write more exact entries into the
change log.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: three tables in the schema `search`, each with a partition for each place

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and a change in the module `catalog`

**Performance Goals**: an edit is in the index within 2 seconds

**Constraints**: one worker writes the index

**Scale/Scope**: 20,000 products, 4 channels and 2 languages. Larger catalogs are the subject of X2

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 9 requirements, but two modules. See Complexity Tracking |
| II. Modules own their data | Pass | `search` uses only `catalog::api` |
| III. Local work is one transaction | Pass | F16 |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The request needs the permission `catalog.view` |
| VI. Tests prove the hard cases | Pass | Random changes, compared with a rebuild |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/025-product-index/     # spec, plan, research, data-model, quickstart, contracts/http.md, contracts/changes.md, tasks
modules/catalog/src/shop/    # mod.rs: how a product looks in shops. store.rs, changes.rs: which products a change concerns
modules/catalog/src/commands/ # category.rs, placement.rs, market.rs, attribute.rs: more exact entries
modules/catalog/tests/shop.rs
modules/search/              # the module: migrations, src/index.rs, src/queries.rs, tests
shop/src/main.rs             # has the module
docs/guides/find-products.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Edits one after another, and the entries in the index |
| Story 2, SC-002 | Random commands, and a comparison with a rebuild, also in the middle of one |
| FR-007 | The number of writes after changes without an effect |
| Story 3 | Requests, also without the permission |
| SC-001, SC-003 | Measured |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| Work in two modules | The index needs a question that the catalog could not answer: how do 500 products look in all shops? | A spec for the catalog alone would show nothing that works |
