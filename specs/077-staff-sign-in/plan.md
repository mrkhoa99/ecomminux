# Implementation Plan: Staff sign-in, and managing staff and roles

**Branch**: `077-staff-sign-in` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The module `access` gets passwords, sign-ins and codes for staff, and endpoints for the commands that exist. The framework learns that the text of a sign-in belongs to a staff member, and gets the tools for passwords, which the module `customer` has today. The module `email` sends the invitations.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `argon2`, which moves from `customer` to the framework. Nothing new

**Storage**: PostgreSQL 18, schema `access`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change of the module `access`, of the framework crates `kernel` and `http`, and of the modules `email`, `setting` and `customer`

**Performance Goals**: recognising a staff member adds less than 1 ms

**Constraints**: nothing is remembered between requests, so that lost access counts at once

**Scale/Scope**: 19 endpoints, 4 tables

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 4 stories, 10 requirements |
| II. Modules own their data | Pass | Only `access` knows staff. `email` gets the message through a service |
| III. Local work is one transaction | Pass | The hash of a password is made before the transaction. An email is sent by a job |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | The endpoints run the commands that exist, with the same rules |
| VI. Tests prove the hard cases | Planned | Taking over an account, a new password during sign-ins, secrets |
| VII. Named extension points | Pass | The service `access.messenger`, and the places `access.sign_in_steps`, `access.before_sign_in` and `access.before_password` |
| VIII. Original code | Pass | Nothing was looked at elsewhere |

## Project Structure

```text
framework/kernel/src/password.rs          # moved from the module customer, for both
framework/kernel/src/access/              # a staff member with a sign-in
framework/kernel/src/api/mod.rs           # a public endpoint can move below /v1/admin
modules/access/migrations/0002_sign_in.sql
modules/access/src/sign_in.rs             # sign in and out
modules/access/src/code.rs                # invitations and new passwords
modules/access/src/step.rs                # what other modules can add to the sign-in
modules/access/src/messenger.rs           # the service
modules/access/src/staff.rs               # invite and change staff
modules/access/src/queries.rs             # lists, and who am I
modules/access/src/operator.rs            # add-owner, staff-code
modules/email/src/                        # sends both messages
modules/setting/src/                      # a setting can need another permission
docs/guides/manage-staff.md
```
