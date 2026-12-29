# Implementation Plan: No audit entries of shoppers

**Branch**: `066-no-shopper-audit` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The statement that writes the change log and the audit entry leaves out the entry if the caller is a shopper. Failures of shoppers had no entry before.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: no change of a table

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change of the framework

**Performance Goals**: one entry less to write for each command of a shopper

**Constraints**: nobody else loses an entry

**Scale/Scope**: every command

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 1 story, 4 requirements, only the framework |
| II. Modules own their data | Pass | Only the kernel's own table |
| III. Local work is one transaction | Pass | The entries of all others are still saved with the change |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The caller decides, and not the command. So a module cannot switch it off |
| VI. Tests prove the hard cases | Pass | Every kind of caller with every kind of result |
| VII. Named extension points | Pass | None new |
| VIII. Original code | Pass | See [research.md](./research.md) |

Checked again after the design: no violations.

## Project Structure

```text
specs/066-no-shopper-audit/
framework/kernel/src/command/{tx,database}.rs
framework/kernel/tests/{audit,session}.rs
modules/customer/tests/accounts.rs
docs/guides/read-the-audit-record.md
```
