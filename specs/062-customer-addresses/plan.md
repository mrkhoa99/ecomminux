# Implementation Plan: Customer addresses

**Branch**: `062-customer-addresses` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `customer` gets a table of addresses, and four requests for whoever is signed in. The fields are those of an order.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. A new table `customer.address`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the module `customer`

**Performance Goals**: none. A customer has at most 50 addresses

**Constraints**: no address in the log or the audit record

**Scale/Scope**: a few addresses for each of millions of customers

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 7 requirements, one module |
| II. Modules own their data | Pass | The order keeps its own copy |
| III. Local work is one transaction | Pass | One address stops being the usual one when another one begins |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Every change is a command |
| VI. Tests prove the hard cases | Pass | 60 requests at once, and an order with the longest address |
| VII. Named extension points | Pass | None new. The change log has each change |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/062-customer-addresses/
modules/customer/migrations/0003_address.sql
modules/customer/src/{address,api,lib,queries,store}.rs
modules/customer/tests/addresses.rs
modules/sales/tests/saved_address.rs
docs/guides/sign-in-customers.md
```
