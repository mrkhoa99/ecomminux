# Implementation Plan: Logs and error reports

**Branch**: `070-logs-and-error-reports` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The framework gets the contract `Reporter`. `framework/cli` adds a second listener to `tracing`, next to the log. It copies what is allowed into a queue, and a thread of its own counts and sends.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: the feature `json` of `tracing-subscriber`

**Storage**: none. Reports wait in memory

**Testing**: `cargo test`, with a real program for the log

**Target Platform**: Linux server. macOS for development

**Project Type**: one contract, and a part of the command line

**Performance Goals**: no waiting for requests

**Constraints**: private by default

**Scale/Scope**: every error and warning of a running program

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements |
| II. Modules own their data | Pass | Sending belongs to a module. The framework has no address of a service |
| III. Local work is one transaction | Pass | No service is called in a transaction |
| IV. Exact money | Pass | No money |
| V. One path | Pass | No change of data |
| VI. Tests prove the hard cases | Planned | A silent service, many errors, private texts, and a panic |
| VII. Named extension points | Pass | Two reporters stop the start |
| VIII. Original code | Pass | Our own design |

## Project Structure

```text
specs/070-logs-and-error-reports/
framework/kernel/src/report.rs          # the contract
framework/cli/src/{log,report}.rs       # the format, and the thread that sends
tests/start/                            # a sample reporter that writes to a file
docs/guides/read-the-log.md
```
