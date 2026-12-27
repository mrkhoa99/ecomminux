# Implementation Plan: Stock reservation

**Branch**: `038-stock-reservation` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

Each level gets the number of reserved pieces, and a new table has them by order. Three commands reserve, release and ship. They run inside the command of the order. Another table has the locations of each market.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL 18, two new tables and two new columns in the schema `inventory`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: more of the module `inventory`

**Performance Goals**: 50 ms for an order with 100 variants

**Constraints**: never more reserved than available, no circle of waiting

**Scale/Scope**: 100,000 variants, 100 locations for a market

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Orders use commands. Markets and variants come from `catalog::api` |
| III. Local work is one transaction | Pass | The commands run in the transaction of the order |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Everything that changes stock is a command |
| VI. Tests prove the hard cases | Pass | Many orders at once, cut connections, random orders against a simple calculation |
| VII. Named extension points | Pass | None yet. Choosing locations in another way can become one with S1 |
| VIII. Original code | Pass | Designed from the spec |

## Project Structure

```text
specs/038-stock-reservation/            # spec, plan, research, data-model, quickstart, contracts/http.md, tasks
modules/inventory/
├── migrations/0002_reservation.sql
├── src/allocate.rs                     # which location sends what, without a database
├── src/markets.rs                      # the locations of a market
├── src/reservations.rs                 # reserving, releasing, shipping, and what is available
├── src/store/mod.rs, store/reservations.rs
└── tests/reservations.rs, reservation_race.rs, crash.rs, speed.rs
docs/guides/count-stock.md, reserve-stock.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 to 3, FR-001 to FR-010 | Commands and requests of staff |
| SC-001 | 200 orders at once, and 10 callers with random changes |
| A crash | Connections end while orders repeat their commands |
| SC-002 | Measured |
| SC-003 | Random orders, compared with a simple calculation |
