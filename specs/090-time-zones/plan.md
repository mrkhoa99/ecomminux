# Implementation Plan: Time zones for markets and channels

**Branch**: `090-time-zones` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`Time::local` in the kernel, a time zone for markets and channels in `catalog`, and a saved one in `sales`, `payment` and `invoicing`. `fulfilment` and `download` ask the order.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `jiff` is new

**Storage**: PostgreSQL. Three columns that can be added without a stop

**Testing**: `cargo test`

**Constraints**: a module that starts a payment must name a time zone (`NewPayment::time_zone`)

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 7 requirements. Daily jobs are C19 |
| II. Modules own their data | Pass | Others ask `catalog::api` |
| III. Local work is one transaction | Pass | The time zone is saved with the order |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | One function shows all of these times |
| VI. Tests prove the hard cases | Pass | Another day, the clock change, later changes, old rows |
| VII. Named extension points | Pass | None is new |
| VIII. Original code | Pass | Only columns of others were read, see [research](./research.md) |
