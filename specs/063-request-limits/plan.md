# Implementation Plan: Request limits

**Branch**: `063-request-limits` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

`ecomminux-http` counts each request in memory before it does anything else. The command line has three settings. An endpoint can say how much it costs.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: none. The counts are in memory

**Testing**: `cargo test` with a real PostgreSQL and real programs

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the framework

**Performance Goals**: a refused request needs no database

**Constraints**: no network address in the log

**Scale/Scope**: up to 100,000 senders at once in each copy

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass, with one exception | 3 stories, 8 requirements. See Complexity Tracking |
| II. Modules own their data | Pass | No data |
| III. Local work is one transaction | Pass | Nothing is saved |
| IV. Exact money | Pass | No money |
| V. One path | Pass | One check for all endpoints, also for files and unknown addresses |
| VI. Tests prove the hard cases | Pass | A greedy sender, made-up addresses, many senders, and clients that go away |
| VII. Named extension points | Pass | `Endpoint::counts_as` for modules |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| The module `customer` changes too, in one file | Its endpoints for passwords say how much they cost | Another spec for four short lines. A shop would be open to guessing until then |

## Project Structure

```text
specs/063-request-limits/
framework/http/src/limit.rs          # the counts, and who the sender is
framework/http/src/{error,lib,request}.rs
framework/http/tests/limits.rs
framework/kernel/src/api/mod.rs      # Endpoint::counts_as
framework/cli/src/{config,lib,ops}.rs
modules/customer/src/lib.rs
tests/start/tests/start.rs
docs/guides/open-to-the-internet.md
```
