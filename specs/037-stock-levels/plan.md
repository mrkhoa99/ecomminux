# Implementation Plan: Stock levels

**Branch**: `037-stock-levels` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `inventory` with locations, levels and their history. Counts, corrections and files use the same function to lock and save levels, so that the history can never be forgotten.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, three tables in the new schema `inventory`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module

**Performance Goals**: 100,000 lines within 5 minutes

**Constraints**: no lost change, no level below zero

**Scale/Scope**: 100,000 variants, 1,000 locations at most

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Variants come from `catalog::api` |
| III. Local work is one transaction | Pass | Levels, history and change log are saved together |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Staff, files and agents use commands |
| VI. Tests prove the hard cases | Pass | Many callers at once, compared with the history |
| VII. Named extension points | Pass | None yet |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/037-stock-levels/                 # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/inventory/
├── migrations/0001_stock.sql
├── src/locations.rs                    # adding and changing locations
├── src/levels.rs                       # counts and corrections
├── src/load.rs                         # files
├── src/check.rs, queries.rs, store.rs, api.rs, lib.rs
└── tests/levels.rs, load.rs, race.rs, crash.rs, speed.rs
shop/                                   # has the module in its list
docs/guides/count-stock.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2, FR-001 to FR-007, FR-009, FR-010 | Requests of staff |
| Story 3, FR-008 | Files |
| SC-001 | 10 callers with random changes |
| A crash | Connections end while 8 callers repeat their requests |
| SC-002, SC-003 | Measured |
