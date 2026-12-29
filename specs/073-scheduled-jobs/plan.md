# Implementation Plan: Scheduled jobs

**Branch**: `073-scheduled-jobs` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

A new module `schedule` has the schedules, the log and what staff can do. The framework gets three general tools: rounds, a contract for following jobs, and a way to start a waiting job at once.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new. PostgreSQL knows the time zones

**Storage**: PostgreSQL. Three tables in the schema `schedule`, and one column in `kernel.job`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: one module, and tools of the framework

**Performance Goals**: 50 ms for a page of the log with one million runs

**Constraints**: the state in the log and the job are saved together

**Scale/Scope**: some dozens of schedules, and one run per minute for each at most

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | Staff manage schedules, so they belong to a module. The framework only tells it about jobs |
| III. Local work is one transaction | Pass | Next time, job and run are saved together, and so are the end of a job and of its run |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Everything that staff do is a command |
| VI. Tests prove the hard cases | Planned | 20 workers at once, killed workers, changes of the clock |
| VII. Named extension points | Pass | Modules add schedules at the place `schedule.schedules`. Two modules that follow jobs stop the start |
| VIII. Original code | Pass | Only the public documentation of Magento and Medusa was read |

## Project Structure

```text
specs/073-scheduled-jobs/
framework/kernel/src/round.rs                       # what every worker repeats
framework/kernel/src/job/{follow,mod,steps}.rs      # the contract, any job, and start now
framework/kernel/migrations/kernel/0013_followed_job.sql
framework/worker/src/rounds.rs
framework/cli/src/log.rs                            # the log file
modules/schedule/
docs/guides/run-at-a-fixed-time.md
```
