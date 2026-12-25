# Implementation Plan: Audit Record

**Branch**: `007-audit-record` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

`execute` already knows the caller, the command and the changed records. The statement that writes the change log now
also writes the audit entry, in the same transaction. When a command is refused or fails, its transaction is gone, so
the entry is written straight after it. Commands do not change.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `humantime` 2, new, only in `cli`, to read and print dates. It has no dependencies of its own.
`kernel` also uses the `rt` feature of tokio, which sqlx already turns on

**Storage**: PostgreSQL 18, two new tables in the schema `kernel`

**Testing**: `cargo test` on a real PostgreSQL, with copies that are killed and connections that are cut

**Target Platform**: Linux server. macOS for development

**Project Type**: library, part of `kernel`, and one new command in `cli`

**Performance Goals**: less than 1 ms for each command (spike: about 0.1 ms). First page of a search in less than 1 second (spike: about 1 ms)

**Constraints**: nothing from the input can reach an entry

**Scale/Scope**: about 0.5 KB for each entry with one changed record. 1 million commands need about 0.5 GB

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Almost all in `kernel`, and `cli` only gets a way to call it |
| II. Modules own their data | Pass | Only the kernel touches these tables. Others read through `Database::audit` |
| III. Local work is one transaction | Pass | The entry of a saved command is in the command's transaction |
| IV. Exact money | Pass | No money here |
| V. One path | Pass | Every caller goes through `execute`, so every caller is recorded in the same way |
| VI. Tests prove the hard cases | Pass | Killed copies, cut connections and requests sent together |
| VII. Named extension points | Pass | No new hook. See [contracts/audit.md](./contracts/audit.md) |
| VIII. Original code | Pass | Designed from the spec. Nobody looked at Medusa's `audit` |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/007-audit-record/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── audit.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0004_audit.sql
├── src/
│   ├── audit/
│   │   ├── mod.rs           # the public types, READ_AUDIT, KEEP_AUDIT
│   │   ├── write.rs         # the entry of a command that failed
│   │   ├── read.rs          # Database::audit and Database::audit_changes
│   │   └── keep.rs          # Database::remove_old_audit
│   ├── access/              # the new permission, and a log line for a wrong key
│   └── command/
│       ├── tx.rs            # writes the change log and the entry in one statement
│       ├── database.rs      # writes the entry after a failure, and names the caller in the log
│       └── once.rs          # marks a repeat
├── tests/audit.rs           # needs PostgreSQL
└── tests/audit_log.rs       # alone in its program, because it reads the log
framework/cli/               # `audit`
tests/start/                 # `audit` in the real program, and programs that are killed
docs/guides/read-the-audit-record.md   # new, and small changes in two other guides
```

**Structure Decision**: in `kernel`, because the entry must be in the command's transaction.

## Test Plan

| Spec item | Test |
|---|---|
| Stories 1 and 2, SC-002 | Every kind of caller with every kind of result, compared with the expected entry |
| Story 1, scenario 4 | A command that runs two others has one entry with all the records |
| FR-001, SC-001 | 1,000 commands through two real programs. Some are refused, fail or repeat, and programs are killed. Changes and entries match |
| FR-001, lost connection | Cut the connection during `COMMIT`, before and after it is saved. There is one entry, and it is true |
| FR-004 | The database refuses the entry of a failed command: the caller gets the first error, and the log has the attempt |
| FR-004, visitors and keys | A visitor's failed command and a wrong key are in the log and not in the record |
| FR-005 | A repeat has its own entry and no changed records |
| FR-006, SC-005 | Send secret texts in every input, then search a full database dump of the two tables |
| FR-007 | A normal command without any audit code has an entry. `Command` has no setting for it |
| FR-008 | Every filter alone and together, compared with a simple model. Every page, without gaps or repeats, while new entries arrive |
| FR-008, permission | Refused without `kernel.read_audit`. The real program: `audit` with each option |
| FR-009, story 3, scenario 3 | An owner runs every command that the kernel offers, and every clean-up with its normal time. The earlier entries are still the same |
| FR-010 | Clean-up removes only old entries, has its own entry, and commands continue during it |
| Large command | One command with 100,000 records: all of them can be read, in pages |
| SC-003 | 1 million entries, each filter |
| SC-004 | Middle time of a command with and without the entry |

SC-003 and SC-004 are measured by hand and written in `research.md`. In the normal test run, they would be slow and
their result would depend on the computer.

## Complexity Tracking

No violations. No public function changes. Each command now writes at least one row, also when it changes nothing.
