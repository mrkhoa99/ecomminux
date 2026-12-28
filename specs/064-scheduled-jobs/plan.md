# Implementation Plan: Scheduled jobs

**Branch**: `064-scheduled-jobs` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A table has the next time of each schedule. Every worker looks at it every 10 seconds. Whoever moves the time adds the job, in one statement.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. A new table `kernel.schedule`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the framework

**Performance Goals**: one short read every 10 seconds for each worker

**Constraints**: no clock of a worker is used, only the one of the database

**Scale/Scope**: tens of schedules, and any number of workers

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 7 requirements, only the framework |
| II. Modules own their data | Pass | The kernel has only the time. The job is of the module |
| III. Local work is one transaction | Pass | The new time and the job are saved together |
| IV. Exact money | Pass | No money |
| V. One path | Pass | A scheduled job is a usual job |
| VI. Tests prove the hard cases | Pass | 20 workers at once, days without a worker, a job that has not ended |
| VII. Named extension points | Pass | `Module::schedules` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/064-scheduled-jobs/
framework/kernel/migrations/kernel/0013_schedule.sql
framework/kernel/src/job/{schedule,clean}.rs     # the schedules, and the clean-up of the platform
framework/kernel/src/{module,registry}.rs
framework/worker/src/schedules.rs
framework/worker/tests/schedules.rs
framework/cli/src/ops.rs                         # `schedules` in /status
```
