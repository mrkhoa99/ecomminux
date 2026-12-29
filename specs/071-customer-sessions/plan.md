# Implementation Plan: Sessions in the module `customer`

**Branch**: `071-customer-sessions` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`Tx::start_session`, `end_session` and `end_sessions`, and the table, move to `modules/customer`. The framework gets the contract `Sessions` and keeps `Caller`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. One table moves to the schema `customer`

**Testing**: `cargo test` with a real PostgreSQL. Tests of the framework use a small module of their own

**Target Platform**: Linux server. macOS for development

**Project Type**: one contract of the framework, and a change of a module

**Performance Goals**: less than 1 ms for recognising a customer

**Constraints**: closed when anything fails

**Scale/Scope**: every request of every customer

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 8 requirements |
| II. Modules own their data | Pass | It is what this spec is for |
| III. Local work is one transaction | Pass | The question is asked in the transaction of the command |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The framework asks, so no command can avoid it |
| VI. Tests prove the hard cases | Planned | Failing and silent modules, and a database of the version before |
| VII. Named extension points | Pass | Two modules with sessions stop the start |
| VIII. Original code | Pass | Only our own code moves |

## Project Structure

```text
specs/071-customer-sessions/
framework/kernel/src/access/{session,check,caller}.rs   # the contract, and the check that uses it
framework/kernel/src/{module,registry}.rs
modules/customer/src/{session,store,sign_in,reset}.rs
modules/customer/migrations/0004_session.sql
docs/guides/{sign-in-customers,control-access,project-structure}.md
```
