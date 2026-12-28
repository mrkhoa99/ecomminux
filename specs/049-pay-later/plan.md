# Implementation Plan: Pay later

**Branch**: `049-pay-later` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

Two providers of the core never ask a company. Their payments start as `to_collect` or `waiting`, and a command of staff makes them `received`. The end of the
time makes a payment `declined`. The order follows its payment, as it does already.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, new columns in `payment` and `sales`

**Testing**: `cargo test` with a real PostgreSQL and a worker

**Target Platform**: Linux server. macOS for development

**Project Type**: the modules `payment` and `sales`

**Performance Goals**: an order still takes less than 150 ms

**Constraints**: a payment has one result

**Scale/Scope**: millions of orders, thousands that wait for money

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | `payment` knows nothing about orders. `sales` keeps only until when it waits |
| III. Local work is one transaction | Pass | An order with COD is confirmed where it is saved |
| IV. Exact money | Pass | Staff confirm the exact amount |
| V. One path | Pass | The order follows the payment with the same command as for cards |
| VI. Tests prove the hard cases | Pass | The tests come from the spec, before the code. Many at the same moment |
| VII. Named extension points | Pass | A module can add its own way to pay later with `Provider::later` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/049-pay-later/
modules/payment/migrations/0002_pay_later.sql
modules/payment/src/later.rs           # the two providers, and the command of staff
modules/payment/src/{provider,methods,settle,store,queries}.rs
modules/payment/tests/later.rs
modules/sales/migrations/0004_wait_until.sql
modules/sales/src/unpaid.rs            # the list for staff, and what a buyer sees
modules/sales/src/{place,finish,recover,store}.rs
modules/sales/tests/pay_later.rs
docs/guides/pay-later.md
```

## Complexity Tracking

No exceptions.
