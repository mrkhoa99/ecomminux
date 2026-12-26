# Implementation Plan: Filter counts

**Branch**: `028-filter-counts` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A second public endpoint in the module `search`, which reads the same index with one query. The index does not change. The catalog
gives the names in `api.rs`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: nothing new

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, with a small addition to the catalog

**Performance Goals**: 300 ms for a category with 5,000 products

**Constraints**: only PostgreSQL. One process for each request

**Scale/Scope**: 200,000 products, 4 channels and 2 languages

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 8 requirements, but a small addition to the catalog. See Complexity Tracking |
| II. Modules own their data | Pass | `search` asks the catalog for names through `api.rs` |
| III. Local work is one transaction | Pass | Only reads |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Everybody uses the same request |
| VI. Tests prove the hard cases | Pass | The tests for the rules come before the code, and fail first |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/028-filter-counts/          # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/search/src/wanted.rs      # what the list and its filters have in common, out of list.rs
modules/search/src/count.rs       # the endpoint
modules/search/tests/count.rs, list.rs, random_lists.rs, speed.rs
modules/catalog/src/shop/ask.rs   # filter_attributes, option_names
docs/guides/find-products.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 and 3, FR-006 | Requests as a visitor, also right after staff made something private |
| Story 2, SC-003 | Random products and requests, compared with a simple program |
| Story 2, scenario 2 | Each value of an answer is chosen, and the list is counted |
| SC-001, SC-002 | Measured |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| Two questions in the module `catalog` | Only the catalog knows names and their translations | To keep all names in the index: a new name for a choice would write every product with it again |
