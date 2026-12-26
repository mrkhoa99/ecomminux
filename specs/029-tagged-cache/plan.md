# Implementation Plan: Tagged cache

**Branch**: `029-tagged-cache` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

Each copy keeps answers in memory. A command writes the tags it clears into a table, in its own transaction. Every copy reads that table
four times in a second, and does not trust its answers if it has not done so for a second.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: two small tables, `kernel.cache_clear` and `kernel.cache_removal`

**Testing**: `cargo test` with a real PostgreSQL, several copies in one test

**Target Platform**: Linux server. macOS for development

**Project Type**: a part of the framework, in the kernel

**Performance Goals**: 1 ms for a kept answer

**Constraints**: only PostgreSQL. Never an answer that is older than one second

**Scale/Scope**: 100,000 answers for each copy

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements, only the framework |
| II. Modules own their data | Pass | A module chooses its own names and tags |
| III. Local work is one transaction | Pass | Clears are saved with the change |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Nothing for people or agents changes |
| VI. Tests prove the hard cases | Pass | The tests for clears and copies come before the code. One has constant edits and lost connections |
| VII. Named extension points | Pass | Nothing to replace yet |
| VIII. Original code | Pass | The idea of tags is common, and the code is designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/029-tagged-cache/              # spec, plan, research, data-model, quickstart, contracts/cache.md, tasks
framework/kernel/migrations/kernel/0011_cache.sql
framework/kernel/src/cache/mod.rs    # Cache, Answer, Database::cached
framework/kernel/src/cache/store.rs  # what is kept, and what was cleared. No database
framework/kernel/src/cache/follow.rs # reads the clears
framework/kernel/src/command/tx.rs   # Tx::clear
framework/kernel/tests/cache.rs, cache_speed.rs
framework/cli/src/                   # the setting ECOMMINUX_CACHE_MB, and `cache` in /status
docs/guides/keep-answers.md
```

It is in the kernel and not in a crate of its own, because commands write the clears.

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 3 | Counting how often an answer is made |
| Story 2, SC-001 | Three copies with constant edits, and connections that are cut |
| Late commits, removed clears, many clears | One test for each |
| SC-002 | Measured |
| FR-007, FR-008 | The real program, with several copies |

## Complexity Tracking

No exceptions.
