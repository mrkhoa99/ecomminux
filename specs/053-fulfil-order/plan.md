# Implementation Plan: Fulfil an order

**Branch**: `053-fulfil-order` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `fulfilment` keeps parcels. Before a parcel is saved, held money is taken without a transaction. Then the order is locked, and the parcel and the stock are saved together.
A check in `sales` refuses to cancel an order while a parcel is away.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, a new schema `fulfilment` with 3 tables

**Testing**: `cargo test` with a real PostgreSQL and a worker

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and small additions to `sales` and `payment`

**Performance Goals**: 50 ms for a parcel with 20 lines

**Constraints**: no network call inside a transaction

**Scale/Scope**: millions of parcels

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 9 requirements. `sales` and `payment` get small additions, see below |
| II. Modules own their data | Pass | `fulfilment` uses only `api.rs` of the others. `sales` does not know it |
| III. Local work is one transaction | Pass | The provider is asked before it |
| IV. Exact money | Pass | No calculation |
| V. One path | Pass | Cancelling keeps its one command, with a new check |
| VI. Tests prove the hard cases | Pass | Many at once, and random orders with several people |
| VII. Named extension points | Pass | New place `sales.before_cancel` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/053-fulfil-order/
modules/fulfilment/migrations/0001_parcel.sql
modules/fulfilment/src/{api,lib,send,parcels,open,queries,store}.rs
modules/fulfilment/tests/{parcels,random,speed}.rs
modules/sales/src/{api,cancel,store,lib}.rs   # lock_order, own_order, confirmed_orders, BEFORE_CANCEL
modules/payment/src/{api,take,moves}.rs       # take, has_money
shop/src/main.rs
docs/guides/send-parcels.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Additions to `sales` and `payment` | They are only entry points for the new module | Reading their tables, which principle II forbids |
