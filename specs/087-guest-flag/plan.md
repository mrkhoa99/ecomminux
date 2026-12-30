# Implementation Plan: Guest flag of an order

**Branch**: `087-guest-flag` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

Two generated columns of `sales.purchase`, two fields of an order, and a filter of the list.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL

**Testing**: `cargo test`, over HTTP

**Constraints**: an older copy of the program works with the new columns

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 1 story, 4 requirements, only `sales` |
| II. Modules own their data | Pass | Only a table of `sales`. The number of the customer is a plain number |
| III. Local work is one transaction | Pass | The values are part of the row |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | One source: the owner |
| VI. Tests prove the hard cases | Pass | A guest who registers, pages with a filter, wrong values |
| VII. Named extension points | Pass | Nothing new |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
