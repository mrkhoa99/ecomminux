# Implementation Plan: Response cache

**Branch**: `030-response-cache` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new kind of endpoint, a *shared* read, keeps its answers in the tagged cache. `GET /search/products` and `GET /search/filters` become shared. When the
index is written, it compares the old rows with the new ones, and clears exactly the tags of what is different.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: nothing new

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: framework and modules

**Performance Goals**: 2 ms for a kept page. The index at most 25% slower for edits, and not slower for a rebuild

**Constraints**: never the answer of somebody else

**Scale/Scope**: 100,000 products

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 8 requirements, but three places. See below |
| II. Modules own their data | Pass | `catalog` names its tags in its `api.rs`, and clears them itself |
| III. Local work is one transaction | Pass | Clears are saved with the change |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same endpoints for people and agents |
| VI. Tests prove the hard cases | Pass | The rules for clearing are tested before the code. Random edits compare kept pages with new ones |
| VII. Named extension points | Pass | Nothing to replace yet |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/030-response-cache/               # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
framework/kernel/src/api/shared.rs      # Endpoint::shared_read, Endpoint::shared_list, SharedRead
framework/kernel/src/cache/store.rs     # the longest life of an answer
framework/kernel/src/index/             # Slot::is_read, and a clear after a rebuild
framework/http/src/request.rs           # the mark, and "not modified"
modules/catalog/src/tags.rs             # the tags of the catalog, cleared by its commands
modules/search/src/tags.rs              # what a page depends on, and what a write changes
modules/search/src/{list,count,index}.rs
modules/search/tests/cache.rs, random_cache.rs, speed.rs
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2, SC-003 | Which of many kept pages are made again after one edit |
| SC-001 | Random edits, with rebuilds. Each kept page is compared with one from a program without a cache |
| Story 3 | Requests with marks |
| FR-006 | An endpoint without tags |
| SC-002, SC-004 | Measured, before and after |

## Complexity Tracking

| Exception | Why | Simpler way that was not enough |
|---|---|---|
| Kernel, HTTP, catalog and search in one spec | None of them does anything alone, and no shopper would see a difference | A cache in `search` alone could not clear pages when an image or channel changes |
