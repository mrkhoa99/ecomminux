# Implementation Plan: Attacks on sign-ins are seen

**Branch**: `083-attacks-are-seen` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`access` writes a warning when a wrong answer blocks a staff member. The framework counts the accounts of each sender.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `tracing` in `access`, which the framework has already

**Storage**: only memory

**Testing**: `cargo test` with a real PostgreSQL. The tests read the log

**Constraints**: no network address, email address or password in the log

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 5 requirements. `customer` only calls the framework |
| II. Modules own their data | Pass | Only `access` reads its logins |
| III. Local work is one transaction | Pass | The warning comes after the wrong answer is saved. Only a code outside of the sign-in is told a moment before |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | Every sign-in goes through the same code |
| VI. Tests prove the hard cases | Pass | The tenth right code, blocked accounts, two senders |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
