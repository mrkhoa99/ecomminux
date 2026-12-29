# Implementation Plan: Second step at staff sign-in

**Branch**: `078-second-step` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

A new module `second_step` adds the step `phone_code` to the sign-in of `access`. It keeps the secret of each phone encrypted, and two settings say who needs it.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `ring`, which is used already. Nothing new

**Storage**: PostgreSQL 18, schema `second_step`

**Testing**: `cargo test` with a real PostgreSQL

**Scale/Scope**: 5 endpoints, 2 tables, 3 settings, 2 operator commands

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements |
| II. Modules own their data | Pass | Only IDs of staff. Everything else through `access::api` |
| III. Local work is one transaction | Pass | A code is checked and used up in one transaction |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | Sign-in, blocking and codes for passwords stay in `access` |
| VI. Tests prove the hard cases | Planned | The same code at once, taking over, secrets |
| VII. Named extension points | Pass | It uses `access.sign_in_steps`, as any other module could |
| VIII. Original code | Pass | From the public standard RFC 6238. Nothing was looked at elsewhere |
