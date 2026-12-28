# Implementation Plan: Calculation record

**Branch**: `048-calculation-record` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The modules that calculate give their facts together with the answer, and can calculate again from them. The checkout puts them together, and the order saves
them. Staff read them with the new result.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, one new table in the schema `sales`

**Testing**: `cargo test` with a real PostgreSQL, and saved examples

**Target Platform**: Linux server. macOS for development

**Project Type**: the modules `promotion`, `shipping`, `tax`, `checkout` and `sales`

**Performance Goals**: an order still takes less than 150 ms

**Constraints**: the same input gives the same result

**Scale/Scope**: millions of orders, some kilobytes each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements |
| II. Modules own their data | Pass | Each module makes and reads its own facts. The others only carry them |
| III. Local work is one transaction | Pass | The facts are saved with the order |
| IV. Exact money | Pass | The rules are pure. This proves it |
| V. One path | Pass | A cart and a past order use the same functions |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Random orders, saved examples |
| VII. Named extension points | Pass | Answers of replaced services are facts |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/048-calculation-record/
modules/{promotion,shipping,tax}/src/record.rs   # the facts of each, and how to calculate again
modules/checkout/src/record.rs                   # all together
modules/checkout/tests/samples/                  # examples of this version
modules/sales/migrations/0003_calculation.sql
modules/sales/src/calculation.rs                 # for staff
modules/sales/tests/calculation.rs
docs/guides/explain-an-order.md
```

## Complexity Tracking

No exceptions. Five modules change, but each only gives what it knows already.
