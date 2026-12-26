# Implementation Plan: Load images

**Branch**: `023-load-images` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

The load saves the addresses in a table and adds a job for each new one. The job fetches the file through `ecomminux-files`,
and then a command puts it into the images of the product with `SetImages` from C6.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones. `reqwest` is already used for S3

**Storage**: one new table, `catalog.loaded_image`

**Testing**: `cargo test` with a real PostgreSQL and test servers on this computer

**Target Platform**: Linux server. macOS for development

**Project Type**: a change in the framework and in the module `catalog`

**Performance Goals**: 1,000 photos in 5 minutes

**Constraints**: no network while a transaction is open. Bytes go straight to the storage, so memory does not grow

**Scale/Scope**: 100,000 products, 300,000 images

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass, with an exception below | 3 stories, 10 requirements |
| II. Modules own their data | Pass | The framework knows nothing about products |
| III. Local work is one transaction | Pass | The job fetches without a transaction. Then one command connects the image and ends the job |
| IV. Exact money | Pass | No money |
| V. One path | Pass | `SetImages`, as for staff |
| VI. Tests prove the hard cases | Pass | Killed workers, and addresses that hide a private one |
| VII. Named extension points | Pass | None added |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/023-load-images/          # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
framework/kernel/src/file/work.rs    # what jobs can do with files: make copies, and now fetch
framework/files/src/fetch.rs    # fetches a file safely
framework/cli/src/config.rs     # ECOMMINUX_FETCH_FROM
modules/catalog/
├── migrations/0012_loaded_image.sql
├── src/load/images.rs          # what a line wants, and the job
├── src/load/image_store.rs
└── tests/load_images.rs
docs/guides/load-products.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 and 2 | A test server and a real worker |
| Story 3 | A server that fails in every way. All ranges of addresses that are not public |
| SC-001 | Measured |
| SC-002 | Real programs that are killed |

## Complexity Tracking

| Exception | Why |
|---|---|
| The framework changes too | Fetching safely is not the business of the catalog. Downloads (C8) and other modules need it too |
