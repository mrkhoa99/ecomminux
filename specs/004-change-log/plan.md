# Implementation Plan: Change Log

**Branch**: `004-change-log` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

A command calls `tx.record`, and its entries are written in its own transaction just before the save. A reader
follows the log with a position that is a PostgreSQL snapshot, so it cannot pass over a command that is still
open. A reader that missed removed entries gets an error until it rebuilds.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL 18, in a new schema `kernel`

**Testing**: `cargo test` on a real PostgreSQL, with simultaneous writers and killed readers

**Target Platform**: Linux server. macOS for development

**Project Type**: library, part of `kernel`, and one addition to the operator address in `cli`

**Performance Goals**: one extra statement for each command. A new entry reaches a reader within 1 second

**Constraints**: no silent gap, and no waiting between commands on different records

**Scale/Scope**: every change to shop data. Tested with 1.1 million entries in the log

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass, with a note | 3 stories, 10 requirements. `cli` changes only to show the readers in `/status` |
| II. Modules own their data | Pass | Only the kernel touches its tables. Entries hold IDs, not another module's data |
| III. Local work is one transaction | Pass | Entries are saved with the change. Outside work happens with no transaction open |
| IV. Exact money | Not used | |
| V. One path | Pass | Entries come only from commands |
| VI. Tests prove the hard cases | Pass | Simultaneous writers, kills, removal and restore are tested |
| VII. Named extension points | Pass | See [contracts/change-log.md](./contracts/change-log.md) |
| VIII. Original code | Pass | |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/004-change-log/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── change-log.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0001_change_log.sql
├── build.rs                 # tells Cargo to watch `migrations`
├── src/
│   ├── change/
│   │   ├── mod.rs           # Change, exports
│   │   ├── reader.rs        # follow, finish, rebuild
│   │   └── keep.rs          # remove old entries, report for operators
│   ├── command/tx.rs        # record, nothing_to_record, the check for a forgotten call
│   ├── registry.rs          # reserves the name `kernel`
│   └── setup.rs             # sets up `kernel` first, notices another server
└── tests/change.rs          # needs PostgreSQL
framework/cli/src/ops.rs     # readers in /status
examples/hello/src/people.rs # AddPerson records its change
docs/guides/write-a-command.md, follow-changes.md (new), design-patterns.md
```

**Structure Decision**: part of `kernel`, because commands write the log and every module needs it.

All existing commands, in tests, the sample and the guide, must be changed to say what they changed.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Success, failure, kill, nested commands of two modules, and a forgotten call |
| Story 2, scenario 1 | A slow command starts first and saves last. The reader gets both |
| Story 2, SC-001, SC-002 | 10,000 changes, 20 writers, failures, at least 50 reader kills. Nothing missed, unsaved or in the wrong order |
| Order | A command gets its transaction ID first but edits the record second |
| Story 2, scenarios 4 and 5 | A stopped reader does not delay another. A second copy is refused |
| FR-004 | A command saves while another one, with entries, is still open |
| FR-008 | Killed before and after the save: the reader's result is right, with no second effect |
| Story 3, SC-005 | Old entries removed with a reader behind, in the middle of a part, and during a rebuild |
| Kinds | A removed entry of another kind does not force a rebuild. A new kind does |
| Another server | The saved identity is changed, then the program starts: entries removed, readers must rebuild |
| SC-003 | An entry arrives within 1 second |
| SC-004 | 100,000 entries behind, while commands and another reader run |

## Complexity Tracking

No violations.
