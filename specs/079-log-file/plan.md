# Implementation Plan: Log file

**Branch**: `079-log-file` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`ecomminux-cli` gets a writer that chooses the file by the date and the size, and one more layer for the log. Three settings belong to `run`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `flate2`, which is in the project already

**Storage**: files in a folder, and a backup in a folder or S3

**Testing**: `cargo test`, with a real program for the whole way

**Scale/Scope**: two new files in `ecomminux-cli`, 5 settings

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 9 requirements |
| II. Modules own their data | Pass | It is part of the framework, because it begins before any module |
| III. Local work is one transaction | Pass | No database |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | One log. The file is another place for the same lines |
| VI. Tests prove the hard cases | Planned | Several copies, a broken folder, foreign files |
| VII. Named extension points | Pass | None is needed |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
