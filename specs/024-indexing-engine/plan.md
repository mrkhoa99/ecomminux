# Implementation Plan: Indexing engine

**Branch**: `024-indexing-engine` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

A module implements the trait `Index`. The kernel has the steps, and the worker runs them one after another: some changes,
then some records of the rebuild, then changes again. Because nothing happens at the same time, no write can overtake
another one.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: one new table, `kernel.index_state`. Each module has the tables of its index

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change in the framework

**Performance Goals**: less than 5 ms for each step

**Constraints**: a change waits for at most one step of a rebuild

**Scale/Scope**: 10 indexes, 1 million records

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | The module writes its index. The kernel has only the state |
| III. Local work is one transaction | Pass | Records and progress are saved together |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The module writes with a command |
| VI. Tests prove the hard cases | Pass | Killed workers, reads during rebuilds, a worker that has lost the index |
| VII. Named extension points | Pass | A new part of the module contract |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/024-indexing-engine/   # spec, plan, research, data-model, quickstart, contracts/index.md, tasks
framework/kernel/
├── migrations/kernel/0009_index_state.sql
└── src/index/               # the trait, the steps, and what operators see
framework/worker/src/indexes.rs
framework/worker/tests/indexes.rs
framework/cli/src/indexes.rs # indexes list|rebuild
docs/guides/keep-an-index.md
```

The map of folders planned a crate `framework/index`. The engine is small and needs the inner parts of the change log, so it
is in the kernel and the worker, like jobs and followers.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | A sample index, compared with its records |
| Story 2, SC-001 | A reader that checks every answer during rebuilds |
| Story 3, SC-002 | Dropped workers, and the number of written records |
| FR-008 | A worker that loses its connection in the middle of a batch |
| SC-003 | Measured |

## Complexity Tracking

No violations.
