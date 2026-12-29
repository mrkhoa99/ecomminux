# Implementation Plan: Access as a module

**Branch**: `069-access-module` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`framework/kernel/src/access/{manage,key,names}.rs` and the questions in `check.rs` move to `modules/access`. The framework keeps `Caller`, `Permission`, the check itself and the sessions of customers, and gets the contract `Gatekeeper`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. Five tables move to the schema `access`

**Testing**: `cargo test` with a real PostgreSQL. Tests of the framework use a small gatekeeper of their own

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and one contract of the framework

**Performance Goals**: no more trips for shoppers, one more for others

**Constraints**: closed when anything fails

**Scale/Scope**: every command of every caller

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements. Half a move would leave two places that decide |
| II. Modules own their data | Pass | It is what this spec is for. Only the first storage change touches the old tables |
| III. Local work is one transaction | Pass | The question is asked in the transaction of the command |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The framework asks, so no command can avoid it |
| VI. Tests prove the hard cases | Planned | Failing and silent gatekeepers, owners who remove each other, and a database of the version before |
| VII. Named extension points | Pass | Two gatekeepers stop the start |
| VIII. Original code | Pass | Only our own code moves. Nobody looks at the `rbac` module of Medusa |

## Project Structure

```text
specs/069-access-module/
framework/kernel/src/access/{gatekeeper,check}.rs   # the contract, and the check that uses it
framework/kernel/src/{module,registry,setup}.rs
framework/kernel/tests/support/gate.rs              # a small gatekeeper for tests of the framework
modules/access/                                     # tables, commands, keys, answers, `add-owner`
shop/src/main.rs, examples/hello/src/main.rs
docs/guides/control-access.md
```
