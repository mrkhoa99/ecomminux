# Implementation Plan: Safe Retries

**Branch**: `005-safe-retries` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

`Database::execute_once` runs a command with a retry key. The key is saved first, in the command's own
transaction, so PostgreSQL itself makes a second copy wait. A repeat gets the saved answer. After a lost
connection while saving, the platform runs the same attempt again and so finds out what happened.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `serde_json` (now only a test dependency of `kernel`) and `sha2` (already compiled by sqlx)

**Storage**: PostgreSQL 18, one new table in the schema `kernel`

**Testing**: `cargo test` on a real PostgreSQL, with copies sent together, lost answers and kills

**Target Platform**: Linux server. macOS for development

**Project Type**: library, part of `kernel`

**Performance Goals**: about 0.5 ms more for a request with a key, nothing for one without

**Constraints**: a possibly saved request is never reported as failed

**Scale/Scope**: every request that must not happen twice, such as placing an order

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, only `kernel` |
| II. Modules own their data | Pass | Only the kernel touches `kernel.request` |
| III. Local work is one transaction | Pass | The key, the answer and the changes are saved together |
| IV. Exact money | Pass | Money in an answer keeps its text form, such as `"12.50"` |
| V. One path | Pass | It wraps the same commands. People and agents use the same call |
| VI. Tests prove the hard cases | Pass | Copies sent together, lost answers and kills are tested |
| VII. Named extension points | Pass | See [contracts/safe-retries.md](./contracts/safe-retries.md) |
| VIII. Original code | Pass | |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/005-safe-retries/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── safe-retries.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0002_request.sql
├── src/command/
│   ├── once.rs              # RetryKey, Answer, execute_once, remove_old_requests
│   ├── database.rs          # tries again after an unknown result, only with a key
│   └── error.rs             # KeyReused, AlreadyDone
└── tests/
    ├── retry.rs             # needs PostgreSQL
    └── support/mod.rs       # cuts connections, shared with command.rs
tests/start/                 # kills a real program, then sends the request again
examples/hello/src/people.rs # AddPerson can be run with a key
docs/guides/write-a-command.md, design-patterns.md
specs/003-commands/          # the two new error kinds
```

**Structure Decision**: part of the `command` folder, because it is another way to run a command.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, SC-001 | 1,000 requests with failures, kills and lost `COMMIT` answers, each sent again until it succeeds. One effect each |
| Story 1, scenario 3 | The real program is killed during a request, then the request is sent again |
| Story 1, scenario 4 | `COMMIT` lost before and after PostgreSQL sees it. The caller gets a clear answer |
| Unknown stays unknown | The database cannot be reached after a lost `COMMIT`. The result is `UnknownResult`, not "nothing was saved" |
| Story 2, SC-002 | 1,000 groups of 5 copies. One effect, the same answer 5 times, one of them not a repeat |
| Story 2, scenarios 2 and 3 | Another key does not wait. After a failed first copy, the second does the work |
| FR-005 | A waiting copy stops at the time limit |
| Story 3, SC-003 | The same key with other input, with another command, and from another caller |
| FR-009 | The input is nowhere in `kernel.request` |
| Old answer | An answer that cannot be read gives `AlreadyDone`, and nothing is repeated |
| Change log | A repeat adds no entry |
| FR-010 | Old keys are removed, newer ones still work |

SC-004 needs no new measurement: a request without a key runs none of the new code. The review checks this.

## Complexity Tracking

No violations.
