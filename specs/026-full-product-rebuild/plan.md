# Implementation Plan: Full product rebuild

**Branch**: `026-full-product-rebuild` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

The indexing engine (F16) gets a list of records that wait, and collects statistics about a new copy before it is read. The
product index only names its tables.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: a table `kernel.index_record`

**Testing**: `cargo test` with a real PostgreSQL, and a measurement with 200,000 products

**Target Platform**: Linux server. macOS for development

**Project Type**: a change in the kernel, and a few lines in the module `search`

**Performance Goals**: SC-001 to SC-003

**Constraints**: one worker writes an index

**Scale/Scope**: 200,000 products, and a look at 1,000,000

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 7 requirements |
| II. Modules own their data | Pass | The kernel only counts what is in tables that the module names |
| III. Local work is one transaction | Pass | A record leaves the list in the transaction that writes it |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Commands, as before |
| VI. Tests prove the hard cases | Pass | Killed workers with a long list |
| VII. Named extension points | Pass | `Index::tables` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
framework/kernel/migrations/kernel/0010_index_record.sql
framework/kernel/src/index/      # steps.rs: the list. look.rs: how many wait. mod.rs: Index::tables
framework/cli/src/indexes.rs     # shows how many wait
framework/worker/tests/indexes.rs
modules/search/src/index.rs      # names its tables
modules/search/tests/speed.rs    # the measurement
docs/guides/keep-an-index.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | A street with 3,000 people gets a new name, and one person too. Killed workers |
| FR-007 | A table that is locked, both when it is emptied and when it is examined |
| Story 2 | Readers during a rebuild (from F16), and the statistics after it |
| Story 3 | The status during a large change |
| SC-001 to SC-003 | Measured |
