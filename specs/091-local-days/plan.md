# Implementation Plan: Local days for daily jobs

**Branch**: `091-local-days` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

One function and one table in the module `schedule`, and one function in `catalog::api` that lists the time zones.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL

**Testing**: `cargo test`

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 5 requirements |
| II. Modules own their data | Pass | One new table, in `schedule` |
| III. Local work is one transaction | Pass | The day is marked together with the work |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | The day comes from `Time::local`, as in every answer |
| VI. Tests prove the hard cases | Pass | Four workers, a failure, two years of clock changes |
| VII. Named extension points | Pass | None is new |
| VIII. Original code | Pass | See [research](./research.md) |
