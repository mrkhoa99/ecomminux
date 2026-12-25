# Implementation Plan: Hooks

**Branch**: `009-hooks` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

A place is a typed constant that a module exports. Other modules list their hooks for it, and the registry checks and
sorts them at the start. Checks run inside the command's transaction, which is read-only during that time. Adjustments
are pure functions, so prices stay reproducible. `ecomminux hooks` prints the same list that the program runs.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: no new tables. PostgreSQL savepoints and read-only mode

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new part of `kernel`, and one command in `cli`

**Performance Goals**: less than 0.01 ms for a place without hooks, and 0.1 ms for ten

**Constraints**: a hook is never skipped. A check cannot write

**Scale/Scope**: hundreds of places, and a few hooks at each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Replacing services is F12 |
| II. Modules own their data | Pass | A hook gets the owner's value through its `api.rs`, and reads only its own tables. Hooks cannot be used to announce changes |
| III. Local work is one transaction | Pass | Checks run in the command's transaction. Network calls are forbidden in the guide, as in commands |
| IV. Exact money | Pass | Adjustments get no database, so the same input gives the same result |
| V. One path | Pass | A place belongs to a command, so it counts for people, apps and agents |
| VI. Tests prove the hard cases | Pass | See the test plan |
| VII. Named extension points | Pass | This spec builds them, with a warning for a place that will end |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/009-hooks/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/hooks.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/src/
├── hook/
│   ├── mod.rs           # Hook, Place, the sorted list, and its rules
│   ├── check.rs         # CheckPlace, Checking, read-only access
│   └── adjust.rs        # AdjustPlace
├── module.rs            # Module::places and Module::hooks
├── registry.rs          # checks and sorts them
├── panic.rs             # catches a panic. Moved from framework/http, which uses it too
└── command/
    ├── database.rs      # Database::new gets the registry
    └── tx.rs            # knows the hooks, and that a place failed
framework/kernel/tests/hook.rs
framework/cli/           # `ecomminux hooks`, and warnings at the start
framework/http/          # uses the moved code
examples/hello/          # a place in `people`, and a small module with a check
docs/guides/add-a-hook.md        # new, and small changes in other guides
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | A hook of another module refuses, two of three refuse, a place without hooks |
| Story 2, SC-001 | All 24 orders of four modules, also when one needs another. The result and the list agree |
| US2/AC3 | A negative value in the middle of three adjustments: the log names the right module |
| Story 3 | The printed list, without a database. A warning for a place that will end |
| Edge cases | Unknown place, wrong kind or type, repeated name: code 2 and no storage changes. Two hooks of one module. A slow hook. A conflict runs hooks again. A repeat with the same retry key does not. A nested command |
| FR-006 | A check that tries `UPDATE`, `FOR UPDATE`, and to switch writing on. It sees unsaved changes of the command |
| FR-007 | An error, a panic, a hidden database error, and a command that ignores a refusal. Nothing is saved, and the caller sees no details |
| SC-002 | 1,000 commands at the same time with random refusals and errors |
| SC-003 | Measured by hand, and written in `research.md` |
| SC-004 | Follow the guide in a copy, and count the lines |

## Complexity Tracking

No violations. `Database::new` gets a second argument, which changes 29 calls. [research.md](./research.md) has the
reason.
