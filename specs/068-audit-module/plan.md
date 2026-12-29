# Implementation Plan: Audit as a module

**Branch**: `068-audit-module` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The code of `framework/kernel/src/audit` moves to `modules/audit`. The framework gets two general contracts: `Recorder`, and commands for operators.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. The two tables move to the schema `audit`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and two contracts of the framework

**Performance Goals**: nothing more for shoppers, one trip more for all others

**Constraints**: no entry is lost, neither by the move nor by a crash

**Scale/Scope**: records with many millions of entries

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements. It changes the framework and adds a module, because a move has two sides, and half of it would lose entries |
| II. Modules own their data | Pass | It is what this spec is for. Only the first storage change touches the old tables |
| III. Local work is one transaction | Pass | `saved` runs in the transaction of the command |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The framework calls the recorder, so no command can avoid it |
| VI. Tests prove the hard cases | Planned | Kills, a lost answer to a commit, and a database of the version before |
| VII. Named extension points | Pass | Two recorders stop the start |
| VIII. Original code | Pass | Only our own code moves |

## Project Structure

```text
specs/068-audit-module/
framework/kernel/src/record.rs             # the contract `Recorder`
framework/kernel/src/operator.rs           # commands of modules for operators
framework/kernel/src/{module,registry}.rs
framework/kernel/src/command/{tx,database}.rs
framework/kernel/src/access/               # the names of callers
framework/cli/src/                         # shows and runs the commands of modules
modules/audit/                             # tables, search, clean-up, endpoints, the command `audit`
shop/src/main.rs
docs/guides/{read-the-audit-record,project-structure}.md
```
