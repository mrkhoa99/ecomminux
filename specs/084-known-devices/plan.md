# Implementation Plan: Strangers cannot block an account

**Branch**: `084-known-devices` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

`access` and `customer` each get a table of known devices, and one more field in the requests and answers for signing in.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Storage**: PostgreSQL. One new table in each module, and one new column for open steps

**Testing**: `cargo test` with a real PostgreSQL

**Constraints**: websites that do not know the field go on as before

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass, with a reason | 2 stories, 8 requirements, but two modules. The same rule for staff and customers must not differ |
| II. Modules own their data | Pass | Each module has its own table |
| III. Local work is one transaction | Pass | The device and the sign-in are saved together. After a new password, the device is saved with the password |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | Every sign-in goes through the same code |
| VI. Tests prove the hard cases | Pass | A block while a password is checked, a second step during an attack |
| VII. Named extension points | Pass | Nothing new. The steps of other modules work as before |
| VIII. Original code | Pass | Only the idea is from OWASP |
