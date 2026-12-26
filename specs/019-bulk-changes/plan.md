# Implementation Plan: Bulk changes

**Branch**: `019-bulk-changes` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: accepted without a separate approval. The maintainer asked for the work to go on (2026-12-26)

## Summary

The module `catalog` gets one command, `LoadProduct`, which adds or changes one product by its key. The framework gets a
new kind of endpoint, a **load**: the client sends a file with one input on each line, and the server runs the command
for each line and streams the results back. The server passes over lines that have not changed since the last load
without running the command.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new crate in the project. `ecomminux-http` uses `futures-util`, which axum already brings

**Storage**: PostgreSQL 18, one new table in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL. Real clients (curl, Python, Node, PHP, Ruby) by hand

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`, and a small one of the framework

**Performance Goals**: 100,000 new products in 10 minutes, and unchanged ones in 3. Other callers read a product in 100 ms

**Constraints**: less than 100 MB of additional memory, no transaction open while the server waits for the client, and safe to repeat at any point

**Scale/Scope**: any number of lines, each of up to 1 MB

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module. See Complexity Tracking for the framework |
| II. Modules own their data | Pass | The framework reads lines and knows nothing about products. The keys are in the schema `catalog` |
| III. Local work is one transaction | Pass | One product with its key is one transaction. A line is complete before its transaction begins |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same rules and checks as `CreateProduct` and `EditProduct`, with the same permission |
| VI. Tests prove the hard cases | Pass | Killed loads, and several loads and editors at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | `catalog.before_save_product` also runs for loaded products. No new place |
| VIII. Original code | Pass | Designed from the spec. No import code of Magento or Medusa was used |

## Project Structure

### Documentation (this feature)

[research.md](./research.md), [data-model.md](./data-model.md), [contracts/http.md](./contracts/http.md) and
[quickstart.md](./quickstart.md).

### Source Code (repository root)

```text
framework/kernel/src/api/load.rs   # `Endpoint::load`, and the trait `Load` for its command
framework/http/src/load.rs         # reads lines, runs them, and streams the results
modules/catalog/
├── migrations/0009_product_key.sql
├── src/
│   ├── load/
│   │   ├── mod.rs                 # turns a line into the changes of a product. No database
│   │   └── store.rs               # keys
│   ├── commands/load.rs           # the command `LoadProduct`
│   ├── queries.rs                 # keys in a product, and finding a product by its key
│   └── api.rs, endpoints.rs
└── tests/                         # load, and more in race, http and speed
docs/guides/load-products.md       # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Load 1,000 products and compare them with the file. Each row of the table in the spec |
| Story 2 | Load again without and with changes. Look at versions, change log and staff edits |
| Story 3 | A file with one mistake of each kind. The totals |
| Edge cases | One test for each |
| FR-001, SC-002 | A file of 200 MB, while the memory of the server and the time of other requests are measured |
| FR-009 | Clients that read during the upload, only after it, slowly, and not at all |
| SC-003 | 100 loads are killed at a random point: the client, and the server itself |
| SC-004 | 5 loads and 5 editors at the same time |
| SC-001 | Measured by hand, and written in `research.md` |

## Complexity Tracking

| Exception | Why it is needed | What was not chosen |
|---|---|---|
| `framework/kernel` and `framework/http` change too | A module knows nothing about HTTP, and a body of more than 1 MB is refused today. Prices (P1), stock (I1) and C13 can use the same | A spec of its own: nobody would use it before C7, and it could not be shown working |
