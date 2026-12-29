# Implementation Plan: Own log files of modules

**Branch**: `080-own-log-files` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The kernel gets a checked name and a macro. The program gets one more layer for the log, which chooses the file by the name, and the backup looks into one more folder.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: nothing new

**Storage**: files in a folder, and the backup of F32

**Testing**: `cargo test`, with a real program for the whole way

**Scale/Scope**: one small file in the kernel, one in `ecomminux-cli`, no settings

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 9 requirements |
| II. Modules own their data | Pass | Modules know only a name, never a path |
| III. Local work is one transaction | Pass | No database |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | The same writer and the same backup as the log of the shop |
| VI. Tests prove the hard cases | Pass | Many names at once, paths in names, limits |
| VII. Named extension points | Pass | The name of the log |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
