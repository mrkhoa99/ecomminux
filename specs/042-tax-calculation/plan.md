# Implementation Plan: Tax calculation

**Branch**: `042-tax-calculation` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `tax` with the rates of countries, the settings of markets and the classes of products. The calculation is a pure function, and is
offered as the service `tax.calculation`. The kernel gets one function that takes a percentage out of an amount.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, three tables in the schema `tax`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, one function in the kernel, and one more export of the catalog

**Performance Goals**: 50 ms for 100 lines

**Constraints**: everything adds up to the cent. A missing rate never counts as zero

**Scale/Scope**: 250 countries with up to 100 rates, 100,000 products

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of `catalog` and `pricing` |
| III. Local work is one transaction | Pass | Each change is one command. Tax is never asked inside one |
| IV. Exact money | Pass | Only the kernel rounds, once for each rate. The moment is an input |
| V. One path | Pass | Commands for people, apps and agents |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Random orders against a simple calculation |
| VII. Named extension points | Pass | The service `tax.calculation` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/042-tax-calculation/           # spec, plan, research, data-model, quickstart, contracts, tasks
framework/kernel/src/money/amount.rs # `Amount::percentage_inside`
modules/tax/migrations/0001_tax.sql
modules/tax/src/api.rs               # what other modules can use
modules/tax/src/calculate.rs         # the calculation. No database
modules/tax/src/taxes.rs             # the service, the question, and the checks of an answer
modules/tax/src/commands.rs, queries.rs, store.rs
modules/tax/tests/                   # settings, taxes, replaced, random, race, speed
docs/guides/charge-tax.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3 | Over HTTP, with each scenario |
| FR-001 to FR-004, FR-007, FR-010 | Each error of the contract, the permissions and the change log |
| FR-009 | A module that replaces the calculation, with good, wrong and slow answers |
| SC-001 | Random orders against a slow and simple calculation |
| SC-002 | Measured |
| SC-003 | 10 callers change one country |

## Complexity Tracking

No exceptions.
