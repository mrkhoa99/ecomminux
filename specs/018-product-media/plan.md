# Implementation Plan: Product media

**Branch**: `018-product-media` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: approved

## Summary

The module `catalog` gets a list of images for each product, with links to option values and texts in each language. One
command saves the whole list. The file storage (F17) gets one small addition: it measures the width and height of an
image while it is sent.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: new: `imagesize` 0.15 (MIT) and `kamadak-exif` 0.6 (BSD-2-Clause), only in `framework/files`. They bring one more crate, `mutate_once`

**Storage**: PostgreSQL 18, three new tables in the schema `catalog`, one new column in `product`, two in `kernel.file`

**Testing**: `cargo test` with a real PostgreSQL. The images go to a folder and to an S3 server

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products and 500,000 images, 100 ms for a product with 100 images and 1,000 variants, 200 ms for a page of a channel

**Constraints**: no link to a value that is gone, no accepted change is lost, and a command never contacts the file storage

**Scale/Scope**: 100 images for each product, 20 MB for each image

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module. See Complexity Tracking for the framework |
| II. Modules own their data | Pass | The catalog saves only the ID of a file, and asks the kernel for the rest |
| III. Local work is one transaction | Pass | The list, the uses of the files and the change log entry are one transaction |
| IV. Exact money | Pass | No money |
| V. One path | Pass | One command for staff, apps and agents, with permissions that exist |
| VI. Tests prove the hard cases | Pass | Images, option values and languages are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | No new ones, because the spec asks for none |
| VIII. Original code | Pass | Designed from the spec. No Magento gallery or Medusa code was used |

## Project Structure

### Documentation (this feature)

[research.md](./research.md), [data-model.md](./data-model.md), [contracts/http.md](./contracts/http.md) and
[quickstart.md](./quickstart.md).

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0006_image_size.sql
└── src/file/                 # `File` also has the width and height
framework/files/src/image.rs  # measures an image while it is sent
modules/catalog/
├── migrations/0008_image.sql
├── src/
│   ├── image/
│   │   ├── mod.rs            # the list, its rules, and which images a variant gets. No database
│   │   └── store.rs
│   ├── commands/image.rs     # save the images of a product
│   ├── commands/edit.rs      # a value with an image cannot be removed
│   ├── queries/image.rs      # images with all their texts
│   ├── queries.rs, queries/{market,special}.rs   # images in products and lists
│   ├── language/store.rs, commands/language.rs   # texts keep a language in use
│   └── api.rs, endpoints.rs, lib.rs
└── tests/                    # image, and more in race, http and speed
docs/guides/product-images.md # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Send images, add, move and remove them, and read the product and the lists. All problems together |
| Story 2 | The table of the spec, for each variant. A new size. A value that is removed or renamed |
| Story 3 | Texts in two languages, read in three. The list of missing texts, also in pages of 1 |
| Edge cases | One test for each |
| FR-002 | Real images of each type, turned by the camera, damaged and cut off. The results are compared with Chrome |
| FR-004 | 10 callers change the same images, while others edit the product |
| FR-007, SC-003 | Images are linked while values are removed, languages go away and the clean-up of files runs |
| FR-010 | The command and each request, with and without the permission |
| SC-001, SC-004 | Measured by hand in a large shop, and written in `research.md` |

## Complexity Tracking

| Exception | Why it is needed | What was not chosen |
|---|---|---|
| `kernel.file` and `framework/files` change too | Only the upload sees the bytes. A command must not wait for the storage | A spec of its own: it would be two columns that nobody uses yet |
