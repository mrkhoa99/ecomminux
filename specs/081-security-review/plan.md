# Implementation Plan: Security review

**Branch**: `081-security-review` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

Read everything that a stranger or a staff member with few permissions can reach. Fix what is small, and put the rest on the map.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: nothing new in the program. `cargo deny` in CI

**Storage**: no new tables

**Testing**: `cargo test`. Each fix is taken out once, to see its test fail

**Scale/Scope**: a few lines in `checkout`, `email`, `ecomminux-files` and `ecomminux-cli`

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 4 stories, 5 requirements. Larger work has its own rows on the map |
| II. Modules own their data | Pass | Nothing changes |
| III. Local work is one transaction | Pass | Nothing changes |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | The limit, the permission and the way to open a file were there already |
| VI. Tests prove the hard cases | Pass | One for each fix |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
