# Implementation Plan: Background worker

**Branch**: `020-background-worker` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for the work to go on

## Summary

A command adds a row to `kernel.job` in its own transaction. Workers take rows for 60 seconds and renew this while they
work. The last step of a job can be a command that is saved together with deleting the row, so it counts exactly once. A
crash needs no special code: the 60 seconds end, and another worker takes the row.

Followers use the reader of F4. The worker runs the loop that the guide of F4 shows until now.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: one new table, `kernel.job`

**Testing**: `cargo test` with a real PostgreSQL, and real programs that are killed

**Target Platform**: Linux server. macOS for development

**Project Type**: a new framework crate `worker`, and parts in `kernel` and `cli`

**Performance Goals**: less than 10 ms to find the next jobs among 100,000

**Constraints**: no transaction is open while a job works outside the database

**Scale/Scope**: some hundred thousand waiting jobs, and any number of workers

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Jobs at a fixed time are F14 |
| II. Modules own their data | Pass | A module lists its jobs. Others add them only through its `api.rs` |
| III. Local work is one transaction | Pass | The job is saved with the change. Network work runs between transactions, and a crash repeats it |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Jobs change data only with commands, which are in the audit record |
| VI. Tests prove the hard cases | Pass | Killed programs, frozen workers and lost connections. See the test plan |
| VII. Named extension points | Pass | Jobs and followers are listed by the module |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/020-background-worker/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/background.md
└── tasks.md
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0007_job.sql
├── src/job/             # Job, JobKind, Work, adding, taking and ending, and what operators see
├── src/change/follow.rs # Follow, Follower
├── src/module.rs        # Module::jobs, Module::followers
└── src/registry.rs      # checks their names
framework/worker/        # new crate: runs jobs and followers
framework/cli/           # starts the worker, `jobs` in /status, `ecomminux jobs list | retry | remove`
tests/start/             # programs that are killed
docs/guides/work-in-the-background.md   # new, and `follow-changes.md` gets shorter
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | A saved and a failed command. A worker that is stopped during short and long jobs |
| Story 2 | Jobs that fail twice, always, for ever, with a panic, with old input, or never end. Pauses are read from the table, and tests move the time |
| Story 3 | First build, changes, two workers, a failing update |
| FR-004 | A worker whose job was taken by another one meanwhile: its command is refused |
| FR-007 | A kind with only slow jobs next to a fast one |
| SC-001, SC-004 | Three real programs that are killed at random |
| SC-003 | Measured with 100,000 jobs |

## Complexity Tracking

No violations.
