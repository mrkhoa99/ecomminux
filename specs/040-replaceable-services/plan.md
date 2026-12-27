# Implementation Plan: Replaceable services

**Branch**: `040-replaceable-services` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A service is a typed constant that a module exports, with a Rust trait as its type. The registry collects the implementation of each
owner and the replacements of other modules, and refuses two for one service. Commands and reads get the one that counts by the constant.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: none

**Testing**: `cargo test`, with a real PostgreSQL for commands and the start

**Target Platform**: Linux server. macOS for development

**Project Type**: a part of the framework, in the kernel and the command line

**Performance Goals**: less than 0.001 ms to get a service

**Constraints**: a replacement is never ignored silently

**Scale/Scope**: tens of services

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements, only the framework |
| II. Modules own their data | Pass | A service is part of `api.rs`. It gets what its owner gives |
| III. Local work is one transaction | Pass | Nothing changes. The guide repeats the rule about calls to other companies |
| IV. Exact money | Pass | No money. The contract of each service must say what counts there |
| V. One path | Pass | The same implementation for people, apps and agents |
| VI. Tests prove the hard cases | Pass | The tests come before the code |
| VII. Named extension points | Pass | This spec builds the second kind, and stops at two replacements |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/040-replaceable-services/       # spec, plan, research, data-model, quickstart, contracts/services.md, tasks
framework/kernel/src/service.rs       # Service, Offer, Replacement, Services
framework/kernel/src/module.rs        # Module::services and Module::replacements
framework/kernel/src/registry.rs      # checks and collects them
framework/kernel/src/command/         # Database::services and Tx::services
framework/kernel/tests/service.rs
framework/cli/src/services.rs         # `ecomminux services`, and the lines at the start
tests/start/tests/services.rs         # with the real program
examples/hello/src/                   # a service in `people`, and a small module that replaces it
docs/guides/replace-a-service.md
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | With and without a replacement, in a command and while reading |
| SC-001 | All 24 orders of four modules. What answers and the list agree |
| Story 2, FR-005 | Two and three replacements, twice in one module, an unknown service, another trait. With the real program: code 2 and no storage changes |
| Story 3 | The printed list without a database, and the lines in the log |
| FR-006 | A service that is not listed, in a command that would save |
| FR-008 | An old service with and without a replacement |
| SC-002 | Measured |
| SC-003 | The lines of the sample module |

## Complexity Tracking

No exceptions.
