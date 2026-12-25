# Implementation Plan: Identity and Permissions

**Branch**: `006-identity-permissions` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

Every call to `execute` names its caller, and every command names its permission. The check is one SQL query, sent
together with the time limit at the start of the command's transaction. Nothing is cached, so a change of access
counts at once on every copy of the platform.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `getrandom` 0.4 becomes a direct dependency of `kernel`, for access keys. sqlx already compiles it

**Storage**: PostgreSQL 18, six new tables in the schema `kernel`

**Testing**: `cargo test` on a real PostgreSQL, with every kind of caller, and requests sent together

**Target Platform**: Linux server. macOS for development

**Project Type**: library, part of `kernel`, and one new command in `cli`

**Performance Goals**: the check adds less than 1 ms (spike: about 0.1 ms or less)

**Constraints**: no cached permissions. An access key never reaches the database or the log

**Scale/Scope**: thousands of callers, hundreds of permissions

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Almost all in `kernel`, and `cli` only gets a way to call it |
| II. Modules own their data | Pass | Only the kernel touches these tables. Modules declare permissions through `Module` |
| III. Local work is one transaction | Pass | The check runs in the command's transaction. Changes of access are normal commands |
| IV. Exact money | Pass | No money here |
| V. One path | Pass | Staff, apps and agents use the same call and the same check |
| VI. Tests prove the hard cases | Pass | Owners who remove each other, and access removed during requests |
| VII. Named extension points | Pass | See [contracts/access.md](./contracts/access.md) |
| VIII. Original code | Pass | Designed from the spec. Nobody looked at Medusa's `rbac` |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/006-identity-permissions/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── access.md
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0003_access.sql
├── src/
│   ├── access/
│   │   ├── mod.rs           # Permission, Access
│   │   ├── caller.rs        # Caller
│   │   ├── key.rs           # AccessKey, create and cancel, find the caller of a key
│   │   ├── check.rs         # the query, and Database::check for reads
│   │   └── manage.rs        # commands for staff, apps, agents and roles
│   ├── command/             # `execute` takes a caller, `Tx::caller`, RetryKey without a caller, errors
│   ├── module.rs            # Module::permissions
│   ├── registry.rs          # checks the declared permissions
│   └── setup.rs             # saves the declared permissions
└── tests/access.rs          # needs PostgreSQL
framework/cli/               # `add-owner`
examples/hello/, tests/start/ and the existing tests   # name a caller and a permission
docs/guides/control-access.md                          # new, and small changes in three other guides
specs/003-commands/, specs/005-safe-retries/           # the new call and errors
```

**Structure Decision**: in `kernel`, because every command needs the check. A separate crate would need a connection
point that has only one user.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, SC-001 | Every kind of caller with every combination of 4 sample permissions, compared with a simple model |
| FR-002 | A command without `ACCESS` does not compile. An undeclared permission is an error that names the command, also for an owner |
| FR-003 | A refused command changes nothing. A repeat with a retry key after losing access gets no saved answer |
| FR-004 | A permission with a wrong name, or declared twice, stops the start |
| Story 2 | Apps and agents with keys: unknown, expired and cancelled give the same error. An agent stops with its staff member and at its expiry date |
| FR-008, SC-002 | 1,000 requests through two separate `Database` values while access is removed in five ways. None that starts afterwards is allowed |
| FR-009 | Try to gain access in every way: give a role, edit a role, create a key, switch on, renew, or act as an agent |
| SC-003 | 1,000 rounds of two owners who remove each other |
| SC-004 | Search a full database dump and the log for the keys |
| SC-005 | Middle time of a command with and without the check |
| Story 3, scenario 1 | The real program: `add-owner` on an empty database |
| FR-010 | `Database::check` agrees with `execute` for every case of SC-001 |

## Complexity Tracking

No violations. This plan changes the signature of `execute` and `execute_once`. That is allowed now, because nothing
has been released.
