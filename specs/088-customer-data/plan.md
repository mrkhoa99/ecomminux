# Implementation Plan: Delete and export the data of a customer

**Branch**: `088-customer-data` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The module `customer` deletes and exports. Each module adds its own part at one of two places. `sales` keeps the list of orders.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL

**Testing**: `cargo test`, over HTTP, with all modules that know customers

**Constraints**: documents never change

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements |
| II. Modules own their data | Pass | Each module reads and deletes only its own tables |
| III. Local work is one transaction | Pass | The deletion and the list |
| IV. Exact money | Pass | No amounts are calculated |
| V. One path | Pass | One deletion for customers and staff. One check of the password |
| VI. Tests prove the hard cases | Pass | A running request, a failing list, a search of the whole database |
| VII. Named extension points | Pass | `customer.delete_data` and `customer.export_data` |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
