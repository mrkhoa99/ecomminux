# Implementation Plan: Categories

**Branch**: `012-categories` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

The module `catalog` gets two tables: one for categories, each with its parent, and one for products in categories. A place
is a large number with free space around it, so moving one product changes one row. Changes of the tree run one after
another, so two moves can never make a loop together.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, two new tables in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: 200 ms for the tree of 5,000 categories, 50 ms for a page or a move in a category with 100,000 products, 500 ms for a page of a branch

**Constraints**: no loop, no lost change and no place used twice, whatever callers do at the same moment

**Scale/Scope**: 5,000 categories, 10 levels, 100,000 products in one category

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Both tables belong to the catalog |
| III. Local work is one transaction | Pass | Up to 1,000 products are placed in one transaction |
| IV. Exact money | Pass | No money here |
| V. One path | Pass | The same commands for staff, apps and agents, with a new permission for the tree |
| VI. Tests prove the hard cases | Pass | Random moves, sorting and deleting at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | None is added, because no spec needs one yet. Other modules can follow the change log |
| VIII. Original code | Pass | Designed from the spec. No Magento code or category table layout was used |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/012-categories/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/http.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0003_category.sql
├── src/
│   ├── category/
│   │   ├── mod.rs       # the tree in memory: levels, order, loops, names. No database
│   │   ├── place.rs     # finds free places between two others
│   │   └── store.rs     # loads, saves and locks
│   ├── commands/category.rs     # add, edit, move and delete a category
│   ├── commands/placement.rs    # put products in a category, or remove them
│   └── queries.rs, endpoints.rs, api.rs
└── tests/               # category, placement, and more in race, http and speed
docs/guides/use-categories.md    # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Add, rename, sort and move, with the whole tree after each step |
| Story 2 | Add, sort and remove products in two categories. Own products, and those of the whole branch |
| Story 3 | Hide, show and delete, also with something inside |
| Edge cases | One test for each |
| Places | The space between two products is used up, first with one product at a time and then with 1,000 |
| SC-001 | 10 callers make 1,000 random moves, and some add and delete. Then the tree is checked |
| SC-002 | 10 callers place and remove products in one category. Then the places are compared with the accepted changes |
| SC-003 to SC-005 | Measured by hand with 100,000 products, and written in `research.md` |

## Complexity Tracking

No violations.
