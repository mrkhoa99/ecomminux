# Implementation Plan: Imports in the background

**Branch**: `074-background-imports` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

A new module `import` has the imports, the refused lines and the saved imports. The framework gets two general tools: a list of all loads of the project, and a way for a job to read a file. The lines are run by the same code as today.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. Four tables in the schema `import`. The files are where all files of the shop are

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: one module, and tools of the framework

**Performance Goals**: at most 20% slower than a load over a connection

**Constraints**: lines, totals and refused lines must agree after a crash

**Scale/Scope**: files of up to 1 GB and some millions of lines

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | Staff manage imports, so they belong to a module. It does not know the modules whose lines it loads |
| III. Local work is one transaction | Pass | Each line is its own command, as today, and saves its result with it. The position, totals and refused lines are saved together |
| IV. Exact money | Pass | The load of prices is not changed |
| V. One path | Pass | Every line runs the command that a client would call |
| VI. Tests prove the hard cases | Planned | Killed workers, repeated keys, lost permissions |
| VII. Named extension points | Pass | A module that offers a load over HTTP is found by itself |
| VIII. Original code | Pass | Nothing was looked at elsewhere |

## Project Structure

```text
specs/074-background-imports/
framework/kernel/src/api/{load,lines}.rs     # lines are split here, for HTTP and for jobs
framework/kernel/src/file/work.rs            # a job reads a file
framework/http/src/load.rs
framework/files/src/
modules/import/
docs/guides/import-in-the-background.md
```
