# Implementation Plan: Search and filters

**Branch**: `027-search-filters` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

One public endpoint in the module `search`, and version 2 of its index with words, a name to sort by, and short texts to filter by.
The catalog says in `api.rs` whether a channel is open, which attributes are public, and which images products have.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: new columns in `search.product` and `search.variant`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, with small additions to the catalog and the kernel

**Performance Goals**: a page within 50 ms with 200,000 products

**Constraints**: only PostgreSQL. Visitors can send any request, so its size is limited

**Scale/Scope**: 200,000 products, 4 channels and 2 languages

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 9 requirements, but small additions outside the module. See Complexity Tracking |
| II. Modules own their data | Pass | `search` asks the catalog through `api.rs` |
| III. Local work is one transaction | Pass | Only reads |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Storefronts, apps and agents use the same request |
| VI. Tests prove the hard cases | Pass | The tests for closed channels, private attributes and variants come before the code, and fail first |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/027-search-filters/        # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/search/src/filter.rs     # reads the text of a filter
modules/search/src/list.rs       # the endpoint
modules/search/src/index.rs      # version 2
modules/search/migrations/0002_search.sql
modules/search/tests/list.rs, random_lists.rs, speed.rs
modules/catalog/src/shop/ask.rs  # open_channel, public_attributes, main_images
framework/kernel/src/index/mod.rs # index_slot_since
docs/guides/find-products.md, keep-an-index.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, FR-002 | Requests as a visitor, also right after staff closed something |
| Story 2, SC-003 | Random products and requests, compared with a simple program |
| Story 3 | All pages of a list, also while products change |
| FR-009 | Many wrong requests, and their answers |
| An older index | It answers "try again" until version 2 is complete |
| SC-001, SC-002 | Measured |

## Complexity Tracking

| Exception | Why it is needed | Simpler way that was refused |
|---|---|---|
| Three questions in the module `catalog` | A closed channel must be closed at once, and only the catalog knows that | To keep it in the index, where it arrives later |
| One function in the kernel | After an update, the old index has no words yet, and a search would find nothing without an error | To answer with an empty list |
