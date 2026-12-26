# Implementation Plan: Image sizes

**Branch**: `021-image-sizes` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

A follower of the catalog notices products with images that have no copies yet, and adds a job for each image. At its first
start it does this for all images of the shop. The job reads the original, makes the copies, sends them to the file storage
like any other file, and connects them with the original in its last step.

Copies are rows of `kernel.file` that point to their original. So everything that F17 does for files works for them.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `image` (reads images, in Rust), `moxcms` (colours, already part of `image`), `fast_image_resize`, `webp` (writes WebP with Google's library in C)

**Storage**: two columns in `kernel.file`, and one in `catalog.product_image`

**Testing**: `cargo test` with a real PostgreSQL, both storages, and real programs that are killed

**Target Platform**: Linux server. macOS for development

**Project Type**: parts in the framework crates `files`, `kernel` and `worker`, and in the module `catalog`

**Performance Goals**: a photo with 12 megapixels in less than 5 seconds

**Constraints**: 512 MB of memory for one image

**Scale/Scope**: 500,000 images

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements. Cutting images and AVIF are not included |
| II. Modules own their data | Pass | The catalog asks for copies with functions of the kernel, and never touches its tables |
| III. Local work is one transaction | Pass | Copies are connected in one transaction, together with the end of the job |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Files and copies are saved by commands |
| VI. Tests prove the hard cases | Pass | Killed workers, removed images, huge and damaged files |
| VII. Named extension points | Pass | A job and a follower in the list of the module |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/021-image-sizes/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/http.md
└── tasks.md
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0008_file_copy.sql
├── src/file/copies.rs       # connects copies, and MakeCopies, which the crate `files` implements
└── src/job/mod.rs           # Work::make_copies
framework/files/src/
├── resize.rs                # original bytes in, WebP copies out. No database and no storage
└── copies.rs                # reads the original, and sends the copies
framework/worker/src/lib.rs  # Worker::with_files
modules/catalog/
├── migrations/0010_image_copies.sql
├── src/image/copies.rs      # the follower, the jobs and their commands
└── src/queries/image.rs     # `copies` in the answers
tests/start/                 # workers that are killed
docs/guides/product-images.md
```

## Test Plan

| Spec item | Test |
|---|---|
| FR-001 to FR-003 | Real images of each type, also turned, see-through, grey, with Display P3 colours and with a place. Compared with the expected pixels |
| Story 2 | Products before, during and after the work. A follower sees the change |
| Story 3 | Images without copies in the table, as after an upgrade |
| FR-008 | Files that claim to be huge |
| FR-009 | Images removed before, during and after the work. Clean-up, check and move to another storage |
| SC-002, SC-004 | Measured |
| SC-003 | Real workers that are killed |

## Complexity Tracking

No violations. The C library only writes images, and never reads a file of a stranger.
