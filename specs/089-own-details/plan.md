# Implementation Plan: Customers change their own details

**Branch**: `089-own-details` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

Four requests in the module `customer`, one table, and two new messages that the module `email` sends.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL

**Testing**: `cargo test`, over HTTP, and with a mail server in the test

**Constraints**: a module that replaces `customer.messenger` has two more functions to write

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements |
| II. Modules own their data | Pass | One new table, in `customer` |
| III. Local work is one transaction | Pass | Emails are sent in jobs |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | One check of the own password, also for deleting the account. One way to replace a password |
| VI. Tests prove the hard cases | Pass | Another customer, a thief, a taken address, a mail server that fails |
| VII. Named extension points | Pass | `customer.messenger`, as before |
| VIII. Original code | Pass | Nothing was looked at elsewhere |
