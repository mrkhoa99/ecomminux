# Implementation Plan: Commands

**Branch**: `003-commands` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

A command is a Rust struct that holds its input and implements the `Command` trait. `Database::execute` checks
the input, opens one transaction, runs the command, and saves everything or nothing. A command runs another
module's command inside the same transaction with `tx.run`. Reads use a separate connection pool that
PostgreSQL itself keeps read-only.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new for the program. `tokio` moves from a test dependency of `kernel` to a normal one, for time limits

**Storage**: PostgreSQL 18. The time limit needs version 17 or newer

**Testing**: `cargo test` on a real PostgreSQL, with random failures, killed connections and simultaneous edits

**Target Platform**: Linux server. macOS for development

**Project Type**: library, part of `kernel`

**Performance Goals**: less than 0.5 ms added to each command. The test measured about 0.07 ms on a local database

**Constraints**: a command's result is never reported as saved when it was not

**Scale/Scope**: every change to shop data

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | A module changes another module's data only by running its public command |
| III. Local work is one transaction | Pass, with a limit | One transaction for each command. The compiler cannot stop a network call inside a command, see research item 7 |
| IV. Exact money | Not used | |
| V. One path | Pass | Everyone calls `execute`. The read pool cannot write |
| VI. Tests prove the hard cases | Pass | Failures, kills, conflicts and time limits are tested on PostgreSQL |
| VII. Named extension points | Pass | `Command` is a public contract, see [contracts/command.md](./contracts/command.md) |
| VIII. Original code | Pass | |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/003-commands/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── command.md       # what a developer writes, and what is promised
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── src/
│   └── command/
│       ├── mod.rs           # Command trait, exports
│       ├── database.rs      # Database: execute, read, retries, time limit
│       ├── tx.rs            # Tx: the open transaction, and nested commands
│       ├── error.rs         # CommandError and its kinds, from sqlx errors
│       ├── problems.rs      # Problems: every invalid field
│       └── version.rs       # Version of a record
└── tests/
    ├── command.rs           # needs PostgreSQL
    └── command_log.rs       # what the log says
tests/start/tests/command.rs # kills a real program
examples/hello/src/people.rs # sample command
docs/guides/write-a-command.md
```

**Structure Decision**: part of `kernel`, because every module needs it.

`Database` is not connected to the `ecomminux` program yet. Nothing can call a command until spec F9 adds HTTP,
so that spec connects it.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, SC-001 | 1,000 runs that fail, or lose their connection, at a random point. No half-saved change |
| Story 1, scenario 3 | The real program is killed during a command, then the data is checked |
| Story 1, scenario 5 | The log has the name, duration and result, and does not have the input |
| Story 2 | Commands of two sample modules, with a failure in each place |
| Story 3, SC-002 | 1,000 pairs of simultaneous edits of one version. Exactly one of each pair succeeds |
| FR-007 | A real deadlock is tried again and succeeds, from fresh data |
| FR-008 | A slow command stops at its limit, and does not keep its locks |
| Ignored errors | A command that hides a database error, or a failed nested command, is not reported as saved |
| Unknown result | The connection is cut while saving |
| FR-001 | A write through the read pool is refused |

SC-003 (a simple command in under 30 minutes) needs a person to try it.

## Complexity Tracking

No violations.
