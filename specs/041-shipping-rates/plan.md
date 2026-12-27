# Implementation Plan: Shipping rates

**Branch**: `041-shipping-rates` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `shipping` with methods and weights. The calculation is a pure function over the active methods of a market. It is offered as the
service `shipping.rates`, so another module can replace it. The module checks every answer.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, two tables in the schema `shipping`

**Testing**: `cargo test` with a real PostgreSQL, over HTTP

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, and one more field in `MarketInfo` of the catalog

**Performance Goals**: 50 ms for 100 lines and 100 methods

**Constraints**: a missing weight or price never counts as zero

**Scale/Scope**: 100 methods in a market, 100,000 variants

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements, one module |
| II. Modules own their data | Pass | Uses only `api.rs` of `catalog` and `pricing` |
| III. Local work is one transaction | Pass | Each change is one command. Rates are never asked inside one |
| IV. Exact money | Pass | Prices are chosen, not calculated. No rounding |
| V. One path | Pass | Commands for people, apps and agents |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Random requests against a simple calculation |
| VII. Named extension points | Pass | The service `shipping.rates` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/041-shipping-rates/            # spec, plan, research, data-model, quickstart, contracts, tasks
modules/shipping/migrations/0001_shipping.sql
modules/shipping/src/api.rs          # what other modules can use
modules/shipping/src/check.rs        # the rules for a method. No database
modules/shipping/src/rates.rs        # the service, the calculation, and the checks of an answer
modules/shipping/src/commands.rs, queries.rs, store.rs
modules/shipping/tests/              # methods, rates, replaced, random, race, speed
modules/catalog/src/market/          # `MarketInfo` has the countries
docs/guides/offer-shipping.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2 | Over HTTP, with each scenario |
| Story 3 | A module that replaces the calculation, with good, wrong and slow answers |
| FR-001, FR-004, FR-005, FR-009 | Each error of the contract, the permissions and the change log |
| SC-001 | Random methods and requests against a slow and simple calculation |
| SC-002 | Measured |
| SC-003 | 10 callers change one method |

## Complexity Tracking

No exceptions.
