# Implementation Plan: The log of the scheduled jobs is backed up

**Branch**: `086-schedule-log-backup` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The log of the scheduled jobs uses the files of the other logs, by month, and the same backup looks after them.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: files, and the place for backups

**Testing**: `cargo test`, also with a real program

**Constraints**: no new setting

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 1 story, 6 requirements, only the program |
| II. Modules own their data | Pass | No tables |
| III. Local work is one transaction | Pass | No database |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | All log files go through the same code now |
| VI. Tests prove the hard cases | Pass | Old, last and current months, no place, no log of the shop |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
