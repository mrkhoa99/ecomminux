# Implementation Plan: Dry run

**Branch**: `065-dry-run` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

`Database::dry_run` runs a command as always, with everything up to the last statement, and then takes the transaction back. Over HTTP, it is the header `Dry-Run: true`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: nothing new

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the framework

**Performance Goals**: not slower than the change itself

**Constraints**: a request for a dry run never becomes a real change

**Scale/Scope**: every endpoint made with `Endpoint::command`

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 7 requirements, only the framework |
| II. Modules own their data | Pass | Modules change nothing |
| III. Local work is one transaction | Pass | The transaction is taken back as a whole |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same command, the same checks and the same hooks |
| VI. Tests prove the hard cases | Pass | Every table is compared, for every kind of result |
| VII. Named extension points | Pass | None new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/065-dry-run/
framework/kernel/src/command/{database,mod,tx}.rs   # Database::dry_run
framework/kernel/src/api/mod.rs                     # which endpoints can do it
framework/kernel/tests/dry_run.rs
framework/http/src/{error,file,request}.rs          # the header
framework/http/tests/dry_run.rs
docs/guides/try-a-change.md
```
