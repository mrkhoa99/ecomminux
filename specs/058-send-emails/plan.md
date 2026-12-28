# Implementation Plan: Send emails

**Branch**: `058-send-emails` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The new module `email` replaces the service `customer.messenger`. It reads all its settings for the channel, writes a plain text email, and gives it to the
mail server of the merchant. Staff can send a trial, and see at once what is wrong.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: one new, `lettre` 0.11 (MIT). It writes emails and speaks SMTP. It uses `rustls` and `ring`, which are there already

**Storage**: no tables. The settings are in the module `setting`

**Testing**: `cargo test` with a real PostgreSQL and a small mail server in the test. One test needs the program `openssl`

**Target Platform**: Linux server. macOS for development

**Project Type**: a module

**Performance Goals**: none. It works in jobs

**Constraints**: nothing personal in the log, and no network in a transaction

**Scale/Scope**: a few thousand emails in a day

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 8 requirements, one module |
| II. Modules own their data | Pass | It uses only the `api.rs` of `catalog`, `customer` and `setting` |
| III. Local work is one transaction | Pass | An email is sent in a job, and a trial before the transaction |
| IV. Exact money | Pass | No money |
| V. One path | Pass | A trial is a command with a permission |
| VI. Tests prove the hard cases | Pass | A server that is silent, refuses, or has a wrong certificate |
| VII. Named extension points | Pass | It replaces a service. Another module can do the same |
| VIII. Original code | Pass | Nothing is copied |

Checked again after the design: no violations.

## Project Structure

```text
specs/058-send-emails/
modules/email/src/{lib,api,settings,send,trial}.rs
modules/email/tests/{emails,log}.rs
modules/email/tests/support/mod.rs
shop/src/main.rs
docs/guides/send-emails.md
```
