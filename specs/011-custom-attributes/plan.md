# Implementation Plan: Custom attributes

**Branch**: `011-custom-attributes` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

Attributes are rows in one new table of the catalog. Their values are one JSON column on products and on variants, so a
new attribute needs no change to the storage. The same code checks a value whoever sends it. A rule becomes stricter only
after a check of all saved values, while product saves wait for a moment.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL, one new table and one new column on `product` and on `variant`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products and 50 values each, a read or edit in less than 50 ms, and a stricter rule in less than 5 seconds

**Constraints**: no saved value may break a rule, also when both change at the same moment

**Scale/Scope**: 500 attributes, 1,000 choices each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Other modules see values through `catalog::api::Product` |
| III. Local work is one transaction | Pass | Values are saved with the product. The check and the change of a rule are one transaction |
| IV. Exact money | Pass | No money here. Numbers are exact too, and never floating point |
| V. One path | Pass | The same commands for staff, apps and agents, with a new permission for the attributes |
| VI. Tests prove the hard cases | Pass | Products and rules are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | `catalog.before_save_product` gets the values too |
| VIII. Original code | Pass | Designed from the spec. No Magento EAV schema was used |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/011-custom-attributes/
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
├── migrations/0002_attribute.sql
├── src/
│   ├── attribute/
│   │   ├── mod.rs       # the attribute in memory, and its rules. No database
│   │   ├── value.rs     # checks one value: numbers, dates, choices
│   │   └── store.rs     # loads, saves, locks, and counts values that break a rule
│   ├── commands/attribute.rs    # add and edit an attribute
│   ├── commands/        # create, edit and set_state also handle values
│   ├── product.rs       # values in products and variants
│   ├── store.rs         # saves only the values that change
│   ├── queries.rs       # the list of attributes
│   └── api.rs, endpoints.rs
└── tests/               # attribute, value, and more in race, http, extend and speed
docs/guides/use-attributes.md    # new, for developers of clients and modules
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | One attribute of each kind, all problems together, permissions, the list |
| Story 2 | Set, change and remove each kind on products and variants. Wrong values together with other problems. Required values for a draft, when it becomes active, and for a new variant of an active product |
| Story 3 | Rename, reorder, add and remove choices. Archive and restore with the old values |
| Edge cases | One test for each, with the number of products in the answer |
| FR-005 | Version, change log, hooks, and an edit that changes nothing |
| SC-002 | 10 callers save 1,000 products while choices go and limits change. Then every value is checked again |
| SC-003, SC-004 | Measured by hand with 100,000 products, and written in `research.md` |
| SC-005 | The values just inside and just outside each limit, for each kind |

## Complexity Tracking

No violations.
