# Implementation Plan: Clean old orders of deleted customers

**Branch**: `092-clean-old-orders` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

A preview and a command in `sales`, a column in its list, and a place where `fulfilment` and `invoicing` name the orders that they still need.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL

**Testing**: `cargo test`

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 9 requirements |
| II. Modules own their data | Pass | Each module reads only its own tables |
| III. Local work is one transaction | Pass | Up to 200 orders with their entries in the change log |
| IV. Exact money | Pass | No amount changes |
| V. One path | Pass | The preview and the command find orders with the same function |
| VI. Tests prove the hard cases | Pass | Two staff at once, a later credit note, a search of all tables |
| VII. Named extension points | Pass | `sales.needed_addresses` |
| VIII. Original code | Pass | See [research](./research.md) |
