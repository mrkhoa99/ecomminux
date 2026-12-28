# Implementation Plan: Customer group prices

**Branch**: `060-customer-group-prices` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A price list can be for one group. The calculation gets the group of the buyer, and leaves out lists of other groups. The cart, discounts and totals pass the group on.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new. `pricing` now needs the module `customer`

**Storage**: PostgreSQL. A new column in `pricing.price_list` and in `pricing.past_price`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the module `pricing`

**Performance Goals**: 100 prices within 20 ms, as before

**Constraints**: nobody outside a group learns its prices

**Scale/Scope**: 100,000 variants, 20 lists

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 2 stories, 8 requirements. Four modules, see below |
| II. Modules own their data | Pass | `pricing` asks `customer::api` for the group |
| III. Local work is one transaction | Pass | As before |
| IV. Exact money | Pass | The calculation stays the same |
| V. One path | Pass | One function gives every price |
| VI. Tests prove the hard cases | Pass | Random changes, compared with a simple model |
| VII. Named extension points | Pass | `pricing.unit_price` gets the group |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/060-customer-group-prices/
modules/pricing/migrations/0003_group_price.sql
modules/pricing/src/{api,calculate,current,lib,lists,periods,queries}.rs
modules/pricing/src/store/{current,lists}.rs
modules/pricing/tests/{groups,random_lists}.rs
modules/{cart,promotion,checkout}/src/          # pass the group on
modules/customer/src/{api,store}.rs             # does a group exist?
modules/checkout/tests/groups.rs
docs/guides/{set-prices,customer-groups,find-products}.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Small changes in `cart`, `promotion`, `checkout` and `customer` | A price that is not in the total would be wrong. They only pass the group on | `pricing` only, and the others in another spec: until then, a customer would see one price and pay another |
