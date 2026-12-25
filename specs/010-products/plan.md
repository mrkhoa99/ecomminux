# Implementation Plan: Products and variants

**Branch**: `010-products` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

The first shop module, `modules/catalog`. A change locks the product, loads all of it, applies the change in memory,
finds every problem, and saves the difference. Three commands do everything: create, edit, and set the state. Other
modules add checks and delivery kinds through two places (F11), so the framework itself gets no new feature.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, four tables in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and a new crate for the default project

**Performance Goals**: a product with 1,000 variants in less than 2 seconds. A page of the list in less than 50 ms with 100,000 products

**Constraints**: at most 5 options, 200 values each and 1,000 variants. A request is at most 1 MB (F9)

**Scale/Scope**: 100,000 products and more, with a few variants each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module. Moving the default project is needed for rule II, see below |
| II. Modules own their data | Pass | Only `api.rs` is public. A new test stops the framework from using a module |
| III. Local work is one transaction | Pass | Product, options, variants and change log entry are saved together |
| IV. Exact money | Not used | Prices are P1 |
| V. One path | Pass | One set of commands with permissions, for everybody |
| VI. Tests prove the hard cases | Pass | Races for a SKU and for a product, on a real PostgreSQL |
| VII. Named extension points | Pass | Two places: `catalog.before_save_product` and `catalog.delivery_kinds` |
| VIII. Original code | Pass | Designed from the spec. No Magento code or schema was used |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/010-products/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http.md          # for clients
│   └── modules.md       # for other modules
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0001_product.sql
├── src/
│   ├── lib.rs           # the module, and exports only `api`
│   ├── api.rs           # what other modules can use
│   ├── product.rs       # the product in memory, and its rules. No database
│   ├── delivery.rs      # delivery kinds
│   ├── store.rs         # loads and saves a product
│   ├── commands/        # create, edit, set_state
│   ├── queries.rs       # one product, the list, delivery kinds
│   └── endpoints.rs
└── tests/               # product, race, extend, http
shop/                    # new: the default project, with the program `ecomminux`
framework/cli/           # loses `main.rs`, and stays a library
tests/start/tests/layers.rs      # the framework must not use a module
compose.yaml             # starts `ecomminux` instead of the sample
docs/guides/add-a-delivery-kind.md   # new, and small changes in other guides
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Six variants, a book without options, the answer with three problems, the list by state and SKU, two delivery kinds in one product |
| Story 2 | Only the given fields change, the second of two edits is refused, a new size keeps the IDs, a module that wants a barcode |
| Story 3 | All states and forbidden steps, for a product and for one variant. A product that a module refuses can still be archived and restored |
| Edge cases | One test for each: SKU with other letters and spaces, two variants that swap SKUs, options that are added, renamed, moved and removed, every limit, a kind whose module is gone |
| FR-007, FR-008 | Every endpoint with a caller who may read, may edit, or neither |
| FR-010 | Change log entries, and what `api::variants` says for each state |
| SC-001 | 1,000 products at the same time with 100 SKUs |
| SC-002 | 10 callers, 1,000 edits. Meanwhile a reader checks that the version and the content always belong together |
| SC-003, SC-004 | Measured by hand with 100,000 products, and written in `research.md` |
| SC-005, SC-006 | Follow the contract and the guide in a copy, and count the lines |

## Complexity Tracking

No violations. The default project moves from `framework/cli` to `shop`, because it must list the catalog, and the
framework must not use a module. The program keeps its name, and the Dockerfile stays the same.
