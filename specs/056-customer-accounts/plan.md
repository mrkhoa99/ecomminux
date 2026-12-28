# Implementation Plan: Customer accounts

**Branch**: `056-customer-accounts` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `customer` has the accounts and the codes. The kernel gets sessions and a new kind of caller, `customer 12`. A client sends the text of the session as it
sends an access key, so carts, orders and invoices work for customers without a change.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: one new, `argon2` 0.6 (RustCrypto, only Rust). Passwords need a slow hash, and nobody should write one themselves

**Storage**: PostgreSQL. A new schema `customer` with 2 tables, and the table `kernel.session`

**Testing**: `cargo test` with a real PostgreSQL and a worker

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and an addition to the kernel

**Performance Goals**: less than 1 ms to recognise a customer

**Constraints**: no hash is calculated while a transaction is open. At most 4 at once, each with 19 MB of memory

**Scale/Scope**: millions of accounts

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements. The kernel gets an addition, see below |
| II. Modules own their data | Pass | The module starts and ends sessions only through the kernel |
| III. Local work is one transaction | Pass | Hashes before it, messages in a job after it |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Customers use the same commands as guests |
| VI. Tests prove the hard cases | Pass | Many at once, and a race of a reset with sign-ins |
| VII. Named extension points | Pass | The service `customer.messenger` |
| VIII. Original code | Pass | Designed from the spec and public advice (OWASP, NIST SP 800-63B) |

Checked again after the design: no other violations.

## Project Structure

```text
specs/056-customer-accounts/
framework/kernel/migrations/kernel/0012_session.sql
framework/kernel/src/access/{session,caller,key,check}.rs
framework/kernel/src/command/once.rs       # prepare without a retry key
framework/kernel/src/api/mod.rs            # the endpoint for it
framework/kernel/tests/session.rs
modules/customer/migrations/0001_customer.sql
modules/customer/src/{api,lib,register,sign_in,reset,password,messenger,queries,store}.rs
modules/customer/tests/{accounts,secrets,speed}.rs
shop/src/main.rs
docs/guides/sign-in-customers.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Sessions in the kernel | Every request must find its caller before any module runs, and the framework may not use a module. F19 needs the same | Connecting the text of a visitor to an account: no change of the kernel, but then the cart and the orders are different on each device, and somebody who has planted this text in a browser is signed in too |
